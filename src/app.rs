use std::collections::HashMap;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Margin, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, TextureOptions, Vec2,
    load::{SizeHint, TexturePoll},
    text::{LayoutJob, TextFormat, TextWrapping},
};

use crate::art::{self, Art, ArtCache, ArtMsg};
use crate::config::Config;
use crate::icons;
use crate::library::custom::{CustomGame, GameForm};
use crate::library::{self, Game, Source, UpdateState};

mod agregar;
mod cinema;
mod logros;

// Paleta
const BG: Color32 = Color32::from_rgb(14, 16, 22);
const PANEL: Color32 = Color32::from_rgb(22, 25, 34);
const CARD: Color32 = Color32::from_rgb(30, 34, 46);
const ACCENT: Color32 = Color32::from_rgb(108, 140, 255);
const TEXT: Color32 = Color32::from_rgb(230, 232, 240);
const MUTED: Color32 = Color32::from_rgb(140, 146, 165);
const STEAM_COLOR: Color32 = Color32::from_rgb(27, 120, 200);
const EPIC_COLOR: Color32 = Color32::from_rgb(60, 60, 66);
const FAV_COLOR: Color32 = Color32::from_rgb(255, 196, 61);
const LOCAL_COLOR: Color32 = Color32::from_rgb(112, 84, 190);
const UPDATE_COLOR: Color32 = Color32::from_rgb(26, 117, 214);

const CARD_W: f32 = 160.0;
const CARD_H: f32 = 240.0;
const NAME_H: f32 = 24.0;
const GAP: f32 = 18.0;

#[derive(PartialEq, Clone, Copy)]
enum Filter {
    All,
    Steam,
    Epic,
    Favorites,
    Recent,
    Custom,
}

#[derive(PartialEq, Clone, Copy)]
enum SortMode {
    Name,
    Recent,
}

enum Action {
    Select(String),
    Launch(String),
    ToggleFavorite(String),
    ToggleHidden(String),
    OpenFolder(String),
    ChangeCover(String),
    ChangeBanner(String),
    ResetCover(String),
    ShowAchievements(String),
    EditCustom(String),
    RemoveCustom(String),
}

pub struct LauncherApp {
    games: Vec<Game>,
    warnings: Vec<String>,
    config: Config,
    search: String,
    filter: Filter,
    sort: SortMode,
    show_hidden: bool,
    selected: Option<String>,
    /// Índice de la portada que se está probando para cada juego.
    cover_attempt: HashMap<String, usize>,
    status: Option<(String, Instant)>,
    /// Vista "cine" (banner + filas) en lugar de la cuadrícula clásica.
    cinema: bool,
    cinema_scroll: f32,
    scroll_to_top: bool,
    /// Desplazamiento pendiente de aplicar a cada fila (al pulsar las flechas).
    row_scroll: HashMap<String, cinema::RowAnim>,
    /// Arte encontrado en la red / catálogo de Epic (persistente).
    art_cache: ArtCache,
    art_rx: Option<Receiver<ArtMsg>>,
    settings_open: bool,
    /// Juego cuya ventana de logros está abierta.
    achievements_for: Option<String>,
    ach_filter: logros::AchFilter,
    /// Formulario «Añadir / Editar juego» abierto.
    form: Option<GameForm>,
    confirm_remove: Option<String>,
    was_focused: bool,
    last_refresh: Instant,
    griddb_input: String,
    /// Carrusel del banner: posición y momento del último cambio.
    hero_idx: usize,
    hero_since: f64,
}

impl LauncherApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        icons::install(&cc.egui_ctx);
        // Registrado al final: egui lo prueba antes que los cargadores de egui_extras.
        cc.egui_ctx
            .add_image_loader(std::sync::Arc::new(crate::imgcache::CachedImageLoader::new(cc.egui_ctx.clone())));
        setup_style(&cc.egui_ctx);

        let config = Config::load();
        let mut app = Self {
            cinema: !config.grid_view,
            cinema_scroll: 0.0,
            scroll_to_top: false,
            row_scroll: HashMap::new(),
            art_cache: ArtCache::load(),
            art_rx: None,
            settings_open: false,
            achievements_for: None,
            ach_filter: Default::default(),
            form: None,
            confirm_remove: None,
            was_focused: true,
            last_refresh: Instant::now(),
            griddb_input: String::new(),
            hero_idx: 0,
            hero_since: 0.0,
            games: Vec::new(),
            warnings: Vec::new(),
            config,
            search: String::new(),
            filter: Filter::All,
            sort: SortMode::Name,
            show_hidden: false,
            selected: None,
            cover_attempt: HashMap::new(),
            status: None,
        };
        app.griddb_input = app.config.steamgriddb_key.clone().unwrap_or_default();
        app.rescan();
        app.start_art_search(&cc.egui_ctx, false);
        app
    }

    /// Busca en segundo plano el arte de los juegos que aún no lo tienen en caché.
    fn start_art_search(&mut self, ctx: &egui::Context, force: bool) {
        if self.art_rx.is_some() {
            return;
        }
        let key = self.config.steamgriddb_key.clone().filter(|k| !k.trim().is_empty());
        let requests: Vec<art::Request> = self
            .games
            .iter()
            .filter(|g| {
                force
                    || match self.art_cache.games.get(&g.id) {
                        None => true,
                        Some(a) => key.is_some() && !a.has_images() && !a.griddb_tried,
                    }
            })
            .map(|g| art::Request {
                id: g.id.clone(),
                name: g.name.clone(),
                source: g.source,
                store_id: g.store_id.clone(),
            })
            .collect();
        if requests.is_empty() {
            return;
        }
        self.set_status(format!("Buscando imágenes de {} juegos…", requests.len()));
        self.art_rx = Some(art::spawn(requests, key, ctx.clone()));
    }

    fn poll_art(&mut self) {
        let Some(rx) = &self.art_rx else { return };
        let mut done = None;
        let mut found = Vec::new();
        while let Ok(msg) = rx.try_recv() {
            match msg {
                ArtMsg::Found(id, art) => found.push((id, art)),
                ArtMsg::Done { found, total } => done = Some((found, total)),
            }
        }
        for (id, art) in found {
            self.apply_art(&id, &art);
            self.art_cache.games.insert(id, art);
        }
        if let Some((found, total)) = done {
            self.art_rx = None;
            self.art_cache.save();
            self.set_status(format!("Imágenes encontradas para {found} de {total} juegos"));
        }
    }

    /// Añade las URLs encontradas justo después de las imágenes locales del juego.
    fn apply_art(&mut self, id: &str, art: &Art) {
        let Some(game) = self.games.iter_mut().find(|g| g.id == id) else { return };
        fn put(list: &mut Vec<String>, url: &Option<String>) {
            if let Some(u) = url {
                if !list.contains(u) {
                    let pos = list.iter().take_while(|s| s.starts_with("file://")).count();
                    list.insert(pos, u.clone());
                }
            }
        }
        put(&mut game.covers, &art.cover);
        put(&mut game.landscapes, &art.landscape);
        put(&mut game.heroes, &art.hero);
        put(&mut game.logos, &art.logo);
        if game.description.is_none() {
            game.description = art.description.clone();
        }
        if game.developer.is_none() {
            game.developer = art.developer.clone();
        }
        self.forget_cover_attempts(id);
    }

    fn rescan(&mut self) {
        let result = library::scan_all();
        self.games = result.games;
        self.games.extend(self.config.custom_games.iter().map(CustomGame::to_game));
        self.games.sort_by_key(|g| g.name.to_lowercase());
        self.warnings = result.warnings;
        self.cover_attempt.clear();
        let cached: Vec<(String, Art)> =
            self.art_cache.games.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        for (id, art) in cached {
            self.apply_art(&id, &art);
        }
        if let Some(sel) = &self.selected {
            if !self.games.iter().any(|g| &g.id == sel) {
                self.selected = None;
            }
        }
    }

    /// Al volver a la ventana (p. ej. tras actualizar en Steam) se releen los estados.
    fn refresh_on_focus(&mut self, ctx: &egui::Context) {
        let focused = ctx.input(|i| i.focused);
        let regained = focused && !self.was_focused;
        self.was_focused = focused;
        if !regained || self.last_refresh.elapsed() < Duration::from_secs(10) {
            return;
        }
        self.last_refresh = Instant::now();
        let fresh: HashMap<String, Game> = library::scan_all().games.into_iter().map(|g| (g.id.clone(), g)).collect();
        for game in &mut self.games {
            if let Some(new) = fresh.get(&game.id) {
                game.update = new.update;
                game.achievements = new.achievements.clone();
                game.last_played = new.last_played;
            }
        }
    }

    /// Elige una imagen: la vertical (portada) o la horizontal (filas, tarjetas y banner).
    fn pick_image(&mut self, id: &str, horizontal: bool) {
        let title = if horizontal { "Elegir imagen horizontal" } else { "Elegir portada vertical" };
        let file = rfd::FileDialog::new()
            .set_title(title)
            .add_filter("Imágenes", &["jpg", "jpeg", "png", "webp", "gif", "bmp"])
            .pick_file();
        let Some(path) = file else { return };
        if let Err(e) = crate::library::custom::check_image(&path.to_string_lossy()) {
            self.set_status(e);
            return;
        }
        let uri = format!("file://{}", path.to_string_lossy().replace('\\', "/"));
        let map = if horizontal { &mut self.config.custom_banners } else { &mut self.config.custom_covers };
        map.insert(id.to_string(), uri);
        self.config.save();
        self.forget_cover_attempts(id);
    }

    /// Vuelve a probar todas las imágenes de un juego (portada, apaisada, banner y logo).
    fn forget_cover_attempts(&mut self, id: &str) {
        for prefix in ["", "land:", "hero:", "logo:"] {
            self.cover_attempt.remove(&format!("{prefix}{id}"));
        }
    }

    fn set_cinema(&mut self, on: bool) {
        self.cinema = on;
        self.config.grid_view = !on;
        self.config.save();
        self.scroll_to_top = true;
    }

    fn game(&self, id: &str) -> Option<&Game> {
        self.games.iter().find(|g| g.id == id)
    }

    fn last_played(&self, game: &Game) -> Option<u64> {
        let ours = self.config.last_launched.get(&game.id).copied();
        game.last_played.max(ours)
    }

    fn visible_games(&self) -> Vec<usize> {
        let query = self.search.trim().to_lowercase();
        let mut list: Vec<usize> = self
            .games
            .iter()
            .enumerate()
            .filter(|(_, g)| self.show_hidden || !self.config.hidden.contains(&g.id))
            .filter(|(_, g)| match self.filter {
                Filter::All => true,
                Filter::Steam => g.source == Source::Steam,
                Filter::Epic => g.source == Source::Epic,
                Filter::Favorites => self.config.favorites.contains(&g.id),
                Filter::Recent => self.last_played(g).is_some(),
                Filter::Custom => g.source == Source::Custom,
            })
            .filter(|(_, g)| query.is_empty() || g.name.to_lowercase().contains(&query))
            .map(|(i, _)| i)
            .collect();

        let sort = if self.filter == Filter::Recent { SortMode::Recent } else { self.sort };
        match sort {
            SortMode::Name => {} // ya vienen ordenados por nombre
            SortMode::Recent => list.sort_by(|&a, &b| {
                self.last_played(&self.games[b])
                    .cmp(&self.last_played(&self.games[a]))
                    .then_with(|| self.games[a].name.to_lowercase().cmp(&self.games[b].name.to_lowercase()))
            }),
        }
        // Favoritos primero
        list.sort_by_key(|&i| !self.config.favorites.contains(&self.games[i].id));
        list
    }

    fn set_status(&mut self, msg: impl Into<String>) {
        self.status = Some((msg.into(), Instant::now()));
    }

    fn launch(&mut self, id: &str) {
        let Some(game) = self.game(id).cloned() else { return };
        // Programas y juegos de emulador añadidos a mano: se inician directamente.
        if let Some(custom) = &game.custom {
            match custom.launch() {
                Ok(()) => {
                    self.config.last_launched.insert(game.id.clone(), now_secs());
                    self.config.save();
                    self.set_status(format!("Iniciando {}…", game.name));
                }
                Err(e) => self.set_status(format!("No se pudo iniciar {}: {e}", game.name)),
            }
            return;
        }
        // Con actualización pendiente, "jugar" abre el cliente para actualizar.
        if game.update.is_some() {
            match open::that(&game.update_uri) {
                Ok(()) => self.set_status(format!("Abriendo {} para actualizar {}…", client_name(game.source), game.name)),
                Err(e) => self.set_status(format!("No se pudo abrir {}: {e}", client_name(game.source))),
            }
            return;
        }
        match open::that(&game.launch_uri) {
            Ok(()) => {
                self.config.last_launched.insert(game.id.clone(), now_secs());
                self.config.save();
                self.set_status(format!("Iniciando {} desde {}…", game.name, client_name(game.source)));
            }
            Err(e) => self.set_status(format!(
                "No se pudo iniciar {}: {e}. ¿Está instalado {}?",
                game.name,
                client_name(game.source)
            )),
        }
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::Select(id) => {
                self.selected = Some(id);
                self.scroll_to_top = true;
            }
            Action::Launch(id) => {
                self.selected = Some(id.clone());
                self.launch(&id);
            }
            Action::ToggleFavorite(id) => {
                if !self.config.favorites.remove(&id) {
                    self.config.favorites.insert(id);
                }
                self.config.save();
            }
            Action::ToggleHidden(id) => {
                if !self.config.hidden.remove(&id) {
                    self.config.hidden.insert(id);
                }
                self.config.save();
            }
            Action::OpenFolder(id) => {
                if let Some(dir) = self.game(&id).and_then(|g| g.install_dir.clone()) {
                    if let Err(e) = open::that(&dir) {
                        self.set_status(format!("No se pudo abrir la carpeta: {e}"));
                    }
                }
            }
            Action::ChangeCover(id) => self.pick_image(&id, false),
            Action::ChangeBanner(id) => self.pick_image(&id, true),
            Action::ShowAchievements(id) => {
                self.achievements_for = Some(id);
                self.ach_filter = Default::default();
            }
            Action::EditCustom(id) => self.open_edit_form(&id),
            Action::RemoveCustom(id) => self.confirm_remove = Some(id),
            Action::ResetCover(id) => {
                self.config.custom_covers.remove(&id);
                self.config.custom_banners.remove(&id);
                self.config.save();
                self.forget_cover_attempts(&id);
            }
        }
    }

    // ---------------------------------------------------------------- UI

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.add(
                egui::Image::new(egui::include_image!("../assets/peanut_cat.png"))
                    .fit_to_exact_size(Vec2::splat(34.0))
                    .corner_radius(7),
            );
            ui.label(RichText::new("PeanutCatLauncher").size(22.0).strong().color(TEXT));
            ui.add_space(16.0);

            let search = egui::TextEdit::singleline(&mut self.search)
                .hint_text(icons::label(icons::SEARCH, "Buscar juego…"))
                .desired_width(260.0)
                .margin(Margin::symmetric(10, 6));
            let resp = ui.add(search);
            if ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::F)) {
                resp.request_focus();
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(icons::label(icons::REFRESH, "Recargar")).on_hover_text("Volver a escanear Steam y Epic").clicked() {
                    ui.ctx().forget_all_images();
                    self.rescan();
                    self.set_status(format!("{} juegos encontrados", self.games.len()));
                    self.start_art_search(ui.ctx(), false);
                }
                if ui.button(icons::label(icons::SETTINGS, "Ajustes")).clicked() {
                    self.settings_open = true;
                }
                if ui.button(icons::label(icons::ADD, "Añadir juego")).on_hover_text("Un .exe o un juego de emulador").clicked() {
                    self.open_add_form();
                }
                if ui.button(icons::label(icons::MOVIE, "Vista cine")).on_hover_text("Banner y filas de juegos").clicked() {
                    self.set_cinema(true);
                }
            });
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let counts = |src: Option<Source>| {
                self.games
                    .iter()
                    .filter(|g| self.show_hidden || !self.config.hidden.contains(&g.id))
                    .filter(|g| src.is_none_or(|s| g.source == s))
                    .count()
            };
            let (all, steam, epic, mine) =
                (counts(None), counts(Some(Source::Steam)), counts(Some(Source::Epic)), counts(Some(Source::Custom)));
            let favs = self.config.favorites.len();
            for (f, label) in [
                (Filter::All, format!("Todos ({all})")),
                (Filter::Steam, format!("Steam ({steam})")),
                (Filter::Epic, format!("Epic ({epic})")),
                (Filter::Custom, format!("Mis juegos ({mine})")),
                (Filter::Favorites, format!("{}  Favoritos ({favs})", icons::STAR)),
                (Filter::Recent, icons::label(icons::HISTORY, "Recientes")),
            ] {
                if ui.selectable_label(self.filter == f, label).clicked() {
                    self.filter = f;
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.checkbox(&mut self.show_hidden, "Mostrar ocultos");
                egui::ComboBox::from_id_salt("sort")
                    .selected_text(match self.sort {
                        SortMode::Name => "Nombre",
                        SortMode::Recent => "Jugados recientemente",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.sort, SortMode::Name, "Nombre");
                        ui.selectable_value(&mut self.sort, SortMode::Recent, "Jugados recientemente");
                    });
                ui.label(RichText::new("Ordenar:").color(MUTED));
            });
        });
    }

    fn grid(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let visible = self.visible_games();

        if visible.is_empty() {
            ui.centered_and_justified(|ui| {
                let mut msg = if self.games.is_empty() {
                    "No se encontraron juegos instalados en Steam ni en Epic.".to_string()
                } else {
                    "Ningún juego coincide con el filtro.".to_string()
                };
                for w in &self.warnings {
                    msg.push_str(&format!("\n{w}"));
                }
                ui.label(RichText::new(msg).size(16.0).color(MUTED));
            });
            return;
        }

        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.add_space(8.0);
            let width = ui.available_width();
            let cols = (((width + GAP) / (CARD_W + GAP)).floor() as usize).max(1);
            let used = cols as f32 * CARD_W + (cols - 1) as f32 * GAP;
            let left_pad = ((width - used) / 2.0).max(0.0);

            ui.spacing_mut().item_spacing = Vec2::new(GAP, GAP);
            for row in visible.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.add_space(left_pad - GAP.min(left_pad));
                    for &idx in row {
                        let game = &self.games[idx];
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(CARD_W, CARD_H + NAME_H), Sense::click());
                        if !ui.is_rect_visible(rect) {
                            continue;
                        }
                        let selected = self.selected.as_deref() == Some(game.id.as_str());
                        let cover_rect = Rect::from_min_size(rect.min, Vec2::new(CARD_W, CARD_H));
                        draw_cover(
                            ui,
                            game,
                            &self.config,
                            &mut self.cover_attempt,
                            cover_rect,
                            resp.hovered(),
                            selected,
                        );

                        // Nombre debajo de la portada
                        let name_color = if selected { TEXT } else { MUTED };
                        let galley = one_line(ui, &game.name, 13.0, name_color, CARD_W);
                        ui.painter().galley(
                            Pos2::new(rect.min.x + 2.0, cover_rect.max.y + 6.0),
                            galley,
                            name_color,
                        );

                        let resp = resp.on_hover_text(&game.name);
                        if resp.double_clicked() {
                            actions.push(Action::Launch(game.id.clone()));
                        } else if resp.clicked() {
                            actions.push(Action::Select(game.id.clone()));
                        }
                        let id = game.id.clone();
                        let has_dir = game.install_dir.is_some();
                        let is_fav = self.config.favorites.contains(&id);
                        let is_hidden = self.config.hidden.contains(&id);
                        let has_custom = self.config.custom_covers.contains_key(&id) || self.config.custom_banners.contains_key(&id);
                        let has_ach = game.achievements.is_some();
                        let update = game.update;
                        let is_custom_game = game.custom.is_some();
                        resp.context_menu(|ui| {
                            context_menu(ui, &id, has_dir, is_fav, is_hidden, has_custom, has_ach, update, is_custom_game, actions);
                        });
                    }
                });
            }
            signature(ui, 12.0);
        });
    }

    fn details(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let Some(game) = self.selected.as_deref().and_then(|id| self.game(id)).cloned() else {
            return;
        };
        let is_fav = self.config.favorites.contains(&game.id);
        let is_hidden = self.config.hidden.contains(&game.id);

        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(80.0, 120.0), Sense::hover());
            draw_cover(ui, &game, &self.config, &mut self.cover_attempt, rect, false, false);
            ui.add_space(12.0);

            ui.vertical(|ui| {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    badge(ui, game.source);
                    if is_fav {
                        ui.label(RichText::new(icons::STAR.to_string()).font(icons::font_fill(22.0)).color(FAV_COLOR));
                    }
                    ui.label(RichText::new(&game.name).size(22.0).strong().color(TEXT));
                });

                let mut info = Vec::new();
                match self.last_played(&game) {
                    Some(t) => info.push(format!("Última vez: {}", relative_time(t))),
                    None => info.push("Nunca jugado".to_string()),
                }
                if let Some(size) = game.size_bytes {
                    info.push(format_size(size));
                }
                ui.label(RichText::new(info.join("   •   ")).color(MUTED));
                if let Some(dir) = &game.install_dir {
                    ui.label(RichText::new(dir.to_string_lossy()).small().color(MUTED));
                }

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let label = game.update.map_or("JUGAR".to_string(), |u| u.action().to_uppercase());
                    let play = egui::Button::new(RichText::new(format!("        {label}")).size(17.0).strong().color(Color32::WHITE))
                        .fill(if game.update.is_some() { UPDATE_COLOR } else { ACCENT })
                        .corner_radius(6)
                        .min_size(Vec2::new(140.0, 36.0));
                    let resp = ui.add(play);
                    let icon_x = if game.update.is_some() { 22.0 } else { 28.0 };
                    main_icon(ui.painter(), game.update, resp.rect.left_center() + Vec2::new(icon_x, 0.0), 14.0, Color32::WHITE);
                    if resp.on_hover_text("También: doble clic o Enter").clicked() {
                        actions.push(Action::Launch(game.id.clone()));
                    }
                    let fav_label = icons::label(icons::STAR, if is_fav { "Quitar favorito" } else { "Favorito" });
                    if ui.add(egui::Button::new(fav_label).min_size(Vec2::new(0.0, 36.0))).clicked() {
                        actions.push(Action::ToggleFavorite(game.id.clone()));
                    }
                    if game.install_dir.is_some()
                        && ui.add(egui::Button::new(icons::label(icons::FOLDER, "Carpeta")).min_size(Vec2::new(0.0, 36.0))).clicked()
                    {
                        actions.push(Action::OpenFolder(game.id.clone()));
                    }
                    if let Some(a) = &game.achievements {
                        let text = icons::label(icons::TROPHY, &format!("Logros {}/{}", a.unlocked, a.total()));
                        if ui.add(egui::Button::new(text).min_size(Vec2::new(0.0, 36.0))).clicked() {
                            actions.push(Action::ShowAchievements(game.id.clone()));
                        }
                    }
                    if ui.add(egui::Button::new(icons::label(icons::IMAGE, "Vertical…")).min_size(Vec2::new(0.0, 36.0))).on_hover_text("Cambiar la portada vertical").clicked() {
                        actions.push(Action::ChangeCover(game.id.clone()));
                    }
                    if ui.add(egui::Button::new(icons::label(icons::IMAGE, "Horizontal…")).min_size(Vec2::new(0.0, 36.0))).on_hover_text("Cambiar la imagen horizontal (filas y banner)").clicked() {
                        actions.push(Action::ChangeBanner(game.id.clone()));
                    }
                    let hide_label = if is_hidden { icons::label(icons::VISIBILITY, "Mostrar") } else { icons::label(icons::VISIBILITY_OFF, "Ocultar") };
                    if ui.add(egui::Button::new(hide_label).min_size(Vec2::new(0.0, 36.0))).clicked() {
                        actions.push(Action::ToggleHidden(game.id.clone()));
                    }
                });
            });
        });
    }
}

impl eframe::App for LauncherApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let mut actions = Vec::new();
        self.poll_art();
        self.refresh_on_focus(ui.ctx());
        self.settings_window(ui.ctx());
        // Con la ventana de logros abierta, Enter y Escape no deben afectar a la vista de detrás.
        let modal_open = self.achievements_for.is_some() || self.form.is_some() || self.confirm_remove.is_some();

        if !modal_open && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !ui.ctx().egui_wants_keyboard_input() {
            if let Some(id) = self.selected.clone() {
                actions.push(Action::Launch(id));
            }
        }
        if !modal_open && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.selected = None;
        }

        if !self.cinema {
            egui::Panel::top("top")
                .frame(egui::Frame::new().fill(PANEL).inner_margin(Margin::symmetric(16, 12)))
                .show(ui, |ui| self.top_bar(ui));
        }

        // Barra de estado
        let status = self
            .status
            .as_ref()
            .filter(|(_, t)| t.elapsed() < Duration::from_secs(9))
            .map(|(m, _)| m.clone());
        if status.is_some() || !self.warnings.is_empty() {
            egui::Panel::bottom("status")
                .frame(egui::Frame::new().fill(BG).inner_margin(Margin::symmetric(16, 4)))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if let Some(msg) = &status {
                            ui.label(RichText::new(msg).color(ACCENT));
                        }
                        for w in &self.warnings {
                            ui.label(RichText::new(icons::label(icons::WARNING, w)).color(MUTED));
                        }
                    });
                });
            if status.is_some() {
                ui.ctx().request_repaint_after(Duration::from_millis(500));
            }
        }

        if self.cinema {
            self.cinema_ui(ui, &mut actions);
        } else if self.selected.is_some() {
            egui::Panel::bottom("details")
                .frame(
                    egui::Frame::new()
                        .fill(PANEL)
                        .inner_margin(Margin::symmetric(20, 14))
                        .stroke(Stroke::new(1.0, Color32::from_rgb(40, 45, 60))),
                )
                .show(ui, |ui| self.details(ui, &mut actions));
        }

        if !self.cinema {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(BG).inner_margin(Margin::symmetric(12, 0)))
                .show(ui, |ui| self.grid(ui, &mut actions));
        }

        self.achievements_window(ui.ctx());
        self.form_window(ui.ctx());
        self.confirm_remove_window(ui.ctx());

        for action in actions {
            self.apply(action);
        }
    }
}

impl LauncherApp {
    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        let mut open = true;
        egui::Window::new("Ajustes")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(460.0)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.heading("Imágenes de los juegos");
                ui.label(
                    "Las portadas se obtienen del catálogo local de Epic Games y de la API pública \
                     de la tienda de Steam (los juegos de Epic que también están en Steam se \
                     emparejan por nombre). No necesitan ninguna clave.",
                );
                ui.add_space(8.0);
                ui.label(
                    "Para juegos que no estén en ninguna de las dos, puedes usar SteamGridDB, una \
                     base de datos comunitaria y gratuita. Crea una cuenta, genera tu clave de API \
                     y pégala aquí:",
                );
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.griddb_input)
                            .password(true)
                            .hint_text("Clave de API de SteamGridDB")
                            .desired_width(300.0),
                    );
                    if ui.button("Obtener clave").clicked() {
                        let _ = open::that("https://www.steamgriddb.com/profile/preferences/api");
                    }
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Guardar y buscar").clicked() {
                        let key = self.griddb_input.trim().to_string();
                        self.config.steamgriddb_key = (!key.is_empty()).then_some(key);
                        self.config.save();
                        self.start_art_search(ctx, false);
                    }
                    if ui.button("Volver a buscar todas las imágenes").clicked() {
                        self.start_art_search(ctx, true);
                    }
                });
                if self.art_rx.is_some() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Buscando imágenes…");
                    });
                }
                ui.separator();
                ui.checkbox(&mut self.show_hidden, "Mostrar juegos ocultos");
            });
        if !open {
            self.settings_open = false;
        }
    }
}

// ------------------------------------------------------------ helpers de dibujo

fn context_menu(
    ui: &mut egui::Ui,
    id: &str,
    has_dir: bool,
    is_fav: bool,
    is_hidden: bool,
    has_custom: bool,
    has_achievements: bool,
    update: Option<UpdateState>,
    is_custom_game: bool,
    actions: &mut Vec<Action>,
) {
    let id = id.to_string();
    let main = update.map_or_else(|| icons::label(icons::PLAY, "Jugar"), |u| icons::label(update_glyph(u), u.action()));
    if ui.button(main).clicked() {
        actions.push(Action::Launch(id.clone()));
    }
    if ui.button(icons::label(icons::STAR, if is_fav { "Quitar de favoritos" } else { "Añadir a favoritos" })).clicked() {
        actions.push(Action::ToggleFavorite(id.clone()));
    }
    if has_dir && ui.button(icons::label(icons::FOLDER, "Abrir carpeta")).clicked() {
        actions.push(Action::OpenFolder(id.clone()));
    }
    if has_achievements && ui.button(icons::label(icons::TROPHY, "Ver logros")).clicked() {
        actions.push(Action::ShowAchievements(id.clone()));
    }
    if is_custom_game {
        if ui.button(icons::label(icons::EDIT, "Editar…")).clicked() {
            actions.push(Action::EditCustom(id.clone()));
        }
        if ui.button(icons::label(icons::DELETE, "Quitar de la biblioteca")).clicked() {
            actions.push(Action::RemoveCustom(id.clone()));
        }
    }
    ui.separator();
    if ui.button(icons::label(icons::IMAGE, "Cambiar portada vertical…")).clicked() {
        actions.push(Action::ChangeCover(id.clone()));
    }
    if ui.button(icons::label(icons::IMAGE, "Cambiar imagen horizontal…")).clicked() {
        actions.push(Action::ChangeBanner(id.clone()));
    }
    if has_custom && ui.button(icons::label(icons::REFRESH, "Restaurar imágenes")).clicked() {
        actions.push(Action::ResetCover(id.clone()));
    }
    let hide = if is_hidden { icons::label(icons::VISIBILITY, "Mostrar juego") } else { icons::label(icons::VISIBILITY_OFF, "Ocultar juego") };
    if ui.button(hide).clicked() {
        actions.push(Action::ToggleHidden(id));
    }
}

/// Icono de "reproducir" (Material Symbols, relleno).
fn play_icon(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    icons::paint(painter, icons::PLAY, center, size * 1.7, color, true);
}

/// Firma dibujada a mano: trazos grises muy tenues, al final del contenido (abajo a la derecha).
/// Solo se ve al llegar al final del desplazamiento; no queda fija en pantalla.
fn signature(ui: &mut egui::Ui, margin_right: f32) {
    const W: f32 = 200.0;
    const H: f32 = W * 336.0 / 529.0;
    ui.add_space(36.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), H + 40.0), Sense::hover());
    let art = Rect::from_min_size(
        Pos2::new(rect.max.x - margin_right - W, rect.min.y),
        Vec2::new(W, H),
    );
    if ui.is_rect_visible(art) {
        egui::Image::new(egui::include_image!("../assets/firma.png"))
            .tint(Color32::from_rgba_unmultiplied(185, 188, 198, 70))
            .paint_at(ui, art);
    }
}

fn update_glyph(state: UpdateState) -> char {
    match state {
        UpdateState::Pending => icons::DOWNLOAD,
        UpdateState::Paused => icons::PAUSE,
        UpdateState::Running => icons::SYNC,
    }
}

/// Icono del botón principal: reproducir, o el estado de la actualización.
fn main_icon(painter: &egui::Painter, update: Option<UpdateState>, center: Pos2, size: f32, color: Color32) {
    match update {
        None => play_icon(painter, center, size, color),
        Some(state) => icons::paint(painter, update_glyph(state), center, size * 1.6, color, true),
    }
}

/// Etiqueta azul sobre una portada; `left_bottom` es su esquina inferior izquierda.
fn update_badge(painter: &egui::Painter, state: UpdateState, left_bottom: Pos2) {
    let text = format!("{}  {}", update_glyph(state), match state {
        UpdateState::Pending => "Actualización",
        UpdateState::Paused => "En pausa",
        UpdateState::Running => "Actualizando",
    });
    let galley = painter.layout_no_wrap(text, FontId::proportional(11.5), Color32::WHITE);
    let size = galley.size() + Vec2::new(14.0, 7.0);
    let rect = Rect::from_min_size(left_bottom - Vec2::new(0.0, size.y), size);
    painter.rect_filled(rect, CornerRadius::same(4), UPDATE_COLOR);
    painter.galley(rect.center() - galley.size() / 2.0, galley, Color32::WHITE);
}

enum Img {
    Ready(egui::load::SizedTexture),
    Loading,
    Missing,
}

/// Prueba las URIs en orden y recuerda (por `key`) cuál falló para no reintentarla.
fn load_image(
    ctx: &egui::Context,
    attempts: &mut HashMap<String, usize>,
    key: &str,
    candidates: &[&str],
) -> Img {
    let attempt = attempts.entry(key.to_string()).or_insert(0);
    while let Some(uri) = candidates.get(*attempt) {
        match ctx.try_load_texture(uri, TextureOptions::LINEAR, SizeHint::default()) {
            Ok(TexturePoll::Ready { texture }) => return Img::Ready(texture),
            Ok(TexturePoll::Pending { .. }) => return Img::Loading,
            Err(_) => *attempt += 1, // probar la siguiente
        }
    }
    Img::Missing
}

/// Portadas verticales: la personalizada primero.
/// Imágenes para tarjetas apaisadas: la horizontal que eligió el usuario, luego las apaisadas
/// del juego y, si no hay ninguna, las verticales (la elegida por el usuario primero).
fn landscape_candidates<'a>(game: &'a Game, config: &'a Config) -> Vec<&'a str> {
    config
        .custom_banners
        .get(&game.id)
        .map(String::as_str)
        .into_iter()
        .chain(game.landscapes.iter().map(String::as_str))
        .chain(cover_candidates(game, config))
        .collect()
}

/// Imágenes para el banner grande: la horizontal elegida por el usuario y luego el arte del juego.
fn hero_candidates<'a>(game: &'a Game, config: &'a Config) -> Vec<&'a str> {
    config
        .custom_banners
        .get(&game.id)
        .map(String::as_str)
        .into_iter()
        .chain(game.heroes.iter().map(String::as_str))
        .collect()
}

fn cover_candidates<'a>(game: &'a Game, config: &'a Config) -> Vec<&'a str> {
    config
        .custom_covers
        .get(&game.id)
        .map(String::as_str)
        .into_iter()
        .chain(game.covers.iter().map(String::as_str))
        .collect()
}

/// Pinta la imagen llenando `rect` y recortando lo que sobre (como `object-fit: cover`).
fn paint_image_cover(ui: &egui::Ui, tex: egui::load::SizedTexture, rect: Rect, radius: CornerRadius) {
    let tex_aspect = tex.size.x / tex.size.y;
    let rect_aspect = rect.width() / rect.height();
    let uv = if tex_aspect > rect_aspect {
        let w = rect_aspect / tex_aspect;
        Rect::from_min_max(Pos2::new(0.5 - w / 2.0, 0.0), Pos2::new(0.5 + w / 2.0, 1.0))
    } else {
        let h = tex_aspect / rect_aspect;
        Rect::from_min_max(Pos2::new(0.0, 0.5 - h / 2.0), Pos2::new(1.0, 0.5 + h / 2.0))
    };
    egui::Image::from_texture(tex).uv(uv).corner_radius(radius).paint_at(ui, rect);
}

/// Dibuja la portada de un juego (o un marcador generado si no hay imagen).
fn draw_cover(
    ui: &egui::Ui,
    game: &Game,
    config: &Config,
    attempts: &mut HashMap<String, usize>,
    rect: Rect,
    hovered: bool,
    selected: bool,
) {
    let radius = CornerRadius::same(8);
    let painter = ui.painter_at(rect.expand(3.0));

    let candidates = cover_candidates(game, config);
    let (texture, loading) = match load_image(ui.ctx(), attempts, &game.id, &candidates) {
        Img::Ready(t) => (Some(t), false),
        Img::Loading => (None, true),
        Img::Missing => (None, false),
    };

    match texture {
        Some(tex) => {
            painter.rect_filled(rect, radius, CARD);
            let tex_aspect = tex.size.x / tex.size.y;
            if tex_aspect > 1.0 {
                // Imagen apaisada (cabecera): la centramos completa sobre un fondo.
                draw_placeholder_bg(&painter, rect, &game.name, radius);
                let h = rect.width() / tex_aspect;
                let img_rect = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), h));
                egui::Image::from_texture(tex).paint_at(ui, img_rect);
            } else {
                paint_image_cover(ui, tex, rect, radius);
            }
        }
        None => {
            draw_placeholder_bg(&painter, rect, &game.name, radius);
            if loading {
                painter.text(rect.center(), Align2::CENTER_CENTER, "…", FontId::proportional(28.0), MUTED);
            } else {
                draw_placeholder_text(ui, &painter, rect, &game.name);
            }
        }
    }

    // Insignia de origen
    if rect.width() > 100.0 {
        let label = game.source.label();
        let color = match game.source {
            Source::Steam => STEAM_COLOR,
            Source::Epic => EPIC_COLOR,
            Source::Custom => LOCAL_COLOR,
        };
        let badge = Rect::from_min_size(rect.min + Vec2::new(8.0, 8.0), Vec2::new(label.len() as f32 * 7.5 + 10.0, 18.0));
        painter.rect_filled(badge, CornerRadius::same(4), color.gamma_multiply(0.92));
        painter.text(badge.center(), Align2::CENTER_CENTER, label, FontId::proportional(10.5), Color32::WHITE);

        if config.favorites.contains(&game.id) {
            let c = Pos2::new(rect.max.x - 18.0, rect.min.y + 18.0);
            painter.circle_filled(c, 13.0, Color32::from_black_alpha(150));
            icons::paint(&painter, icons::STAR, c, 18.0, FAV_COLOR, true);
        }
    }

    if hovered {
        painter.rect_filled(rect, radius, Color32::from_black_alpha(90));
        painter.circle_filled(rect.center(), 26.0, ACCENT);
        main_icon(&painter, game.update, rect.center(), 22.0, Color32::WHITE);
    }
    if let Some(state) = game.update {
        if rect.width() > 100.0 && !hovered {
            update_badge(&painter, state, rect.left_bottom() + Vec2::new(8.0, -8.0));
        }
    }
    if selected || hovered {
        let stroke = Stroke::new(if selected { 3.0 } else { 2.0 }, ACCENT);
        painter.rect_stroke(rect, radius, stroke, StrokeKind::Outside);
    }
}

/// Fondo con color derivado del nombre del juego.
fn draw_placeholder_bg(painter: &egui::Painter, rect: Rect, name: &str, radius: CornerRadius) {
    let hash = name.bytes().fold(5381u32, |h, b| h.wrapping_mul(33) ^ b as u32);
    let hue = (hash % 360) as f32 / 360.0;
    let top: Color32 = egui::ecolor::Hsva::new(hue, 0.55, 0.42, 1.0).into();
    let bottom: Color32 = egui::ecolor::Hsva::new((hue + 0.08) % 1.0, 0.65, 0.18, 1.0).into();

    painter.rect_filled(rect, radius, bottom);
    // Degradado vertical sencillo por franjas
    let steps = 24;
    let inner = rect.shrink2(Vec2::new(0.0, radius.nw as f32));
    for i in 0..steps {
        let t0 = i as f32 / steps as f32;
        let t1 = (i + 1) as f32 / steps as f32;
        let band = Rect::from_min_max(
            Pos2::new(rect.min.x, egui::lerp(inner.min.y..=inner.max.y, t0)),
            Pos2::new(rect.max.x, egui::lerp(inner.min.y..=inner.max.y, t1) + 0.5),
        );
        let color = lerp_color(top, bottom, t0);
        painter.rect_filled(band, 0, color);
    }
    painter.rect_filled(
        Rect::from_min_max(rect.min, Pos2::new(rect.max.x, inner.min.y + 1.0)),
        CornerRadius { nw: radius.nw, ne: radius.ne, sw: 0, se: 0 },
        top,
    );
}

fn draw_placeholder_text(ui: &egui::Ui, painter: &egui::Painter, rect: Rect, name: &str) {
    let initials: String = name
        .split_whitespace()
        .filter_map(|w| w.chars().find(|c| c.is_alphanumeric()))
        .take(2)
        .collect::<String>()
        .to_uppercase();
    let big = (rect.width() * 0.3).clamp(18.0, 52.0);
    painter.text(
        rect.center() - Vec2::new(0.0, rect.height() * 0.1),
        Align2::CENTER_CENTER,
        initials,
        FontId::proportional(big),
        Color32::from_white_alpha(230),
    );
    if rect.width() > 100.0 {
        let mut job = LayoutJob::single_section(
            name.to_string(),
            TextFormat { font_id: FontId::proportional(14.0), color: Color32::from_white_alpha(220), ..Default::default() },
        );
        job.wrap = TextWrapping { max_width: rect.width() - 20.0, max_rows: 3, ..Default::default() };
        job.halign = egui::Align::Center;
        let galley = ui.painter().layout_job(job);
        let pos = Pos2::new(rect.center().x, rect.max.y - 16.0 - galley.size().y);
        painter.galley(pos, galley, Color32::WHITE);
    }
}

fn one_line(ui: &egui::Ui, text: &str, size: f32, color: Color32, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::single_section(
        text.to_string(),
        TextFormat { font_id: FontId::proportional(size), color, ..Default::default() },
    );
    job.wrap = TextWrapping { max_width: width - 4.0, max_rows: 1, break_anywhere: true, ..Default::default() };
    ui.painter().layout_job(job)
}

fn badge(ui: &mut egui::Ui, source: Source) {
    let color = match source {
        Source::Steam => STEAM_COLOR,
        Source::Epic => EPIC_COLOR,
        Source::Custom => LOCAL_COLOR,
    };
    egui::Frame::new()
        .fill(color)
        .corner_radius(4)
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(source.label()).size(11.0).strong().color(Color32::WHITE));
        });
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

fn setup_style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        let v = &mut style.visuals;
        v.panel_fill = BG;
        v.window_fill = PANEL;
        v.extreme_bg_color = Color32::from_rgb(10, 12, 17);
        v.selection.bg_fill = ACCENT.gamma_multiply(0.6);
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.widgets.inactive.corner_radius = CornerRadius::same(6);
        v.widgets.hovered.corner_radius = CornerRadius::same(6);
        v.widgets.active.corner_radius = CornerRadius::same(6);
        v.widgets.inactive.weak_bg_fill = CARD;
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(42, 48, 64);
        v.override_text_color = Some(TEXT);
        style.spacing.button_padding = Vec2::new(10.0, 5.0);
        style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    });
}

// ------------------------------------------------------------ utilidades

fn client_name(source: Source) -> &'static str {
    match source {
        Source::Steam => "Steam",
        Source::Epic => "Epic Games",
        Source::Custom => "Mis juegos",
    }
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn relative_time(t: u64) -> String {
    let diff = now_secs().saturating_sub(t);
    match diff {
        0..60 => "hace un momento".into(),
        60..3600 => format!("hace {} min", diff / 60),
        3600..86400 => format!("hace {} h", diff / 3600),
        86400..172800 => "ayer".into(),
        172800..2592000 => format!("hace {} días", diff / 86400),
        2592000..31536000 => format!("hace {} meses", diff / 2592000),
        _ => format!("hace {} años", diff / 31536000),
    }
}

fn format_size(bytes: u64) -> String {
    let gb = bytes as f64 / 1_073_741_824.0;
    if gb >= 1.0 { format!("{gb:.1} GB") } else { format!("{:.0} MB", bytes as f64 / 1_048_576.0) }
}
