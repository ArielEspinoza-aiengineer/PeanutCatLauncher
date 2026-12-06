use std::sync::mpsc::Receiver;
use std::collections::HashMap;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui::{
    self, Align, Color32, CornerRadius, Event, FontFamily, FontId, Id, Key, Margin, Modifiers, Response,
    RichText, Stroke, StrokeKind, TextStyle, Vec2, accesskit,
};

use crate::art::{self, ArtCache, ArtMsg};
use crate::config::Config;
use crate::library::custom::{CustomGame, FormMode, GameForm, preset_for};
use crate::library::{self, Game, Source, UpdateState};

// Alto contraste
const BG: Color32 = Color32::from_rgb(8, 8, 10);
const PANEL: Color32 = Color32::from_rgb(24, 24, 28);
const TEXT: Color32 = Color32::from_rgb(245, 245, 245);
const SOFT: Color32 = Color32::from_rgb(200, 200, 205);
const FOCUS: Color32 = Color32::from_rgb(255, 212, 0);
const BUTTON: Color32 = Color32::from_rgb(40, 40, 46);

const HELP: &str = "Ayuda de PeanutCatLauncher Accesible. \
Tab y Mayúsculas más Tab: moverse entre controles. \
Flechas arriba y abajo: recorrer la lista de juegos. \
Inicio y Fin: primer y último juego. Retroceder página y Avanzar página: saltar de diez en diez. \
En la lista, escribe una letra para saltar al siguiente juego que empieza con ella. \
Intro o Espacio: abrir los detalles del juego. Control más Intro: jugar directamente. \
Control más F: ir a la búsqueda. Escape: volver a la lista o borrar la búsqueda. \
Control más más y Control más menos: cambiar el tamaño del texto. F1: escuchar esta ayuda.";

#[derive(Clone, Copy, PartialEq)]
enum Filter {
    All,
    Steam,
    Epic,
    Favorites,
    Recent,
    Custom,
}

impl Filter {
    fn name(self) -> &'static str {
        match self {
            Filter::All => "Todos",
            Filter::Steam => "Steam",
            Filter::Epic => "Epic Games",
            Filter::Favorites => "Mi lista",
            Filter::Recent => "Jugados recientemente",
            Filter::Custom => "Mis juegos",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Sort {
    Name,
    Recent,
}

#[derive(Clone, PartialEq)]
enum Screen {
    List,
    Details(String),
    Achievements(String),
    /// Formulario añadir / editar juego propio.
    Form,
    ConfirmRemove(String),
}

#[derive(Clone, PartialEq)]
enum FocusTarget {
    Search,
    FirstGame,
    FirstAchievement,
    FormFirst,
    Back,
    Game(String),
    Play,
}

pub struct AccessibleApp {
    games: Vec<Game>,
    warnings: Vec<String>,
    config: Config,
    art_cache: ArtCache,
    art_rx: Option<Receiver<ArtMsg>>,
    search: String,
    filter: Filter,
    sort: Sort,
    screen: Screen,
    /// Texto de la región "en vivo": lo que el lector de pantalla anuncia.
    announcement: String,
    assertive: bool,
    /// Momento en que anunciar el número de resultados tras dejar de escribir.
    search_announce_at: Option<f64>,
    /// Botones de la lista del fotograma anterior (id, índice del juego), para el teclado.
    list_ids: Vec<(Id, usize)>,
    focus_request: Option<FocusTarget>,
    show_help: bool,
    started: bool,
    was_focused: bool,
    last_refresh: Instant,
    form: GameForm,
}

impl AccessibleApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_style(&cc.egui_ctx);
        let mut app = Self {
            games: Vec::new(),
            warnings: Vec::new(),
            config: Config::load(),
            art_cache: ArtCache::load(),
            art_rx: None,
            search: String::new(),
            filter: Filter::All,
            sort: Sort::Name,
            screen: Screen::List,
            announcement: String::new(),
            assertive: false,
            search_announce_at: None,
            list_ids: Vec::new(),
            focus_request: Some(FocusTarget::Search),
            show_help: false,
            started: false,
            was_focused: true,
            last_refresh: Instant::now(),
            form: GameForm::default(),
        };
        app.rescan();
        app.start_description_search(&cc.egui_ctx);
        app
    }

    // ------------------------------------------------------------ datos

    fn rescan(&mut self) {
        let result = library::scan_all();
        self.games = result.games;
        self.games.extend(self.config.custom_games.iter().map(CustomGame::to_game));
        self.games.sort_by_key(|g| g.name.to_lowercase());
        self.warnings = result.warnings;
        for game in &mut self.games {
            if let Some(a) = self.art_cache.games.get(&game.id) {
                game.description = a.description.clone().or(game.description.take());
                game.developer = a.developer.clone().or(game.developer.take());
            }
        }
    }

    /// Al volver a la ventana (p. ej. tras actualizar en Steam) se releen los estados
    /// y se anuncia lo que haya cambiado. No toca la lista ni el foco del teclado.
    fn refresh_on_focus(&mut self, ctx: &egui::Context) {
        let focused = ctx.input(|i| i.focused);
        let regained = focused && !self.was_focused;
        self.was_focused = focused;
        if !regained || self.last_refresh.elapsed() < Duration::from_secs(10) {
            return;
        }
        self.last_refresh = Instant::now();
        let fresh: HashMap<String, Game> = library::scan_all().games.into_iter().map(|g| (g.id.clone(), g)).collect();
        let mut news = Vec::new();
        for game in &mut self.games {
            if let Some(new) = fresh.get(&game.id) {
                news.extend(update_news(&game.name, game.update, new.update));
                game.update = new.update;
                game.achievements = new.achievements.clone();
                game.last_played = new.last_played;
            }
        }
        if !news.is_empty() {
            self.announce(news.join(" "), false);
        }
    }

    /// Descripciones de los juegos que aún no están en la caché compartida con el launcher visual.
    fn start_description_search(&mut self, ctx: &egui::Context) {
        let requests: Vec<art::Request> = self
            .games
            .iter()
            .filter(|g| !self.art_cache.games.contains_key(&g.id))
            .map(|g| art::Request {
                id: g.id.clone(),
                name: g.name.clone(),
                source: g.source,
                store_id: g.store_id.clone(),
            })
            .collect();
        if !requests.is_empty() {
            let key = self.config.steamgriddb_key.clone().filter(|k| !k.trim().is_empty());
            self.art_rx = Some(art::spawn(requests, key, ctx.clone()));
        }
    }

    fn poll_art(&mut self) {
        let Some(rx) = &self.art_rx else { return };
        let mut done = false;
        let mut found = Vec::new();
        while let Ok(msg) = rx.try_recv() {
            match msg {
                ArtMsg::Found(id, a) => found.push((id, a)),
                ArtMsg::Done { .. } => done = true,
            }
        }
        for (id, a) in found {
            if let Some(g) = self.games.iter_mut().find(|g| g.id == id) {
                g.description = g.description.take().or(a.description.clone());
                g.developer = g.developer.take().or(a.developer.clone());
            }
            self.art_cache.games.insert(id, a);
        }
        if done {
            self.art_rx = None;
            self.art_cache.save();
        }
    }

    fn last_played(&self, g: &Game) -> Option<u64> {
        g.last_played.max(self.config.last_launched.get(&g.id).copied())
    }

    fn in_filter(&self, g: &Game, filter: Filter) -> bool {
        !self.config.hidden.contains(&g.id)
            && match filter {
                Filter::All => true,
                Filter::Steam => g.source == Source::Steam,
                Filter::Epic => g.source == Source::Epic,
                Filter::Favorites => self.config.favorites.contains(&g.id),
                Filter::Recent => self.last_played(g).is_some(),
                Filter::Custom => g.source == Source::Custom,
            }
    }

    fn visible(&self) -> Vec<usize> {
        let q = self.search.trim().to_lowercase();
        let mut list: Vec<usize> = (0..self.games.len())
            .filter(|&i| self.in_filter(&self.games[i], self.filter))
            .filter(|&i| q.is_empty() || self.games[i].name.to_lowercase().contains(&q))
            .collect();
        if self.sort == Sort::Recent || self.filter == Filter::Recent {
            list.sort_by_key(|&i| std::cmp::Reverse(self.last_played(&self.games[i])));
        }
        list
    }

    fn count(&self, filter: Filter) -> usize {
        self.games.iter().filter(|g| self.in_filter(g, filter)).count()
    }

    /// Resumen corto que se lee junto al nombre en la lista.
    fn summary(&self, g: &Game) -> String {
        let mut parts = vec![client_name(g.source).to_string()];
        match self.last_played(g) {
            Some(t) => parts.push(format!("jugado {}", relative_time(t))),
            None => parts.push("sin jugar".into()),
        }
        if let Some(u) = g.update {
            parts.push(u.description().into());
        }
        if self.config.favorites.contains(&g.id) {
            parts.push("en Mi lista".into());
        }
        parts.join(", ")
    }

    fn announce(&mut self, msg: impl Into<String>, assertive: bool) {
        let mut msg = msg.into();
        // Si el texto se repite, lo cambiamos levemente para que se vuelva a anunciar.
        if msg == self.announcement.trim_end() {
            msg.push(' ');
        }
        self.announcement = msg;
        self.assertive = assertive;
    }

    fn launch(&mut self, id: &str) {
        let Some(g) = self.games.iter().find(|g| g.id == id).cloned() else { return };
        if let Some(custom) = &g.custom {
            match custom.launch() {
                Ok(()) => {
                    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
                    self.config.last_launched.insert(g.id.clone(), now);
                    self.config.save();
                    self.announce(format!("Iniciando {}.", g.name), true);
                }
                Err(e) => self.announce(format!("No se pudo iniciar {}: {e}", g.name), true),
            }
            return;
        }
        if g.update.is_some() {
            match open::that(&g.update_uri) {
                Ok(()) => self.announce(format!("Abriendo {} para actualizar {}.", client_name(g.source), g.name), true),
                Err(e) => self.announce(format!("No se pudo abrir {}: {e}", client_name(g.source)), true),
            }
            return;
        }
        match open::that(&g.launch_uri) {
            Ok(()) => {
                let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
                self.config.last_launched.insert(g.id.clone(), now);
                self.config.save();
                self.announce(format!("Iniciando {} en {}.", g.name, client_name(g.source)), true);
            }
            Err(e) => self.announce(
                format!("No se pudo iniciar {}. ¿Está instalado {}? Error: {e}", g.name, client_name(g.source)),
                true,
            ),
        }
    }

    fn toggle_favorite(&mut self, id: &str) {
        let name = self.games.iter().find(|g| g.id == id).map(|g| g.name.clone()).unwrap_or_default();
        if self.config.favorites.remove(id) {
            self.announce(format!("{name} quitado de Mi lista."), false);
        } else {
            self.config.favorites.insert(id.to_string());
            self.announce(format!("{name} añadido a Mi lista."), false);
        }
        self.config.save();
    }

    // ------------------------------------------------------------ teclado

    /// Atajos globales y de la lista. Se procesan antes de dibujar, así tienen prioridad.
    fn handle_keys(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F1)) {
            self.show_help = true;
            self.announce(HELP, true);
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::F)) {
            self.screen = Screen::List;
            self.focus_request = Some(FocusTarget::Search);
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            match self.screen.clone() {
                Screen::Achievements(id) | Screen::ConfirmRemove(id) => {
                    self.screen = Screen::Details(id);
                    self.focus_request = Some(FocusTarget::Play);
                }
                Screen::Form => match self.form.editing.clone() {
                    Some(id) => {
                        self.screen = Screen::Details(id);
                        self.focus_request = Some(FocusTarget::Play);
                    }
                    None => {
                        self.screen = Screen::List;
                        self.focus_request = Some(FocusTarget::Search);
                    }
                },
                Screen::Details(id) => {
                    self.screen = Screen::List;
                    self.focus_request = Some(FocusTarget::Game(id));
                }
                Screen::List if !self.search.is_empty() => {
                    self.search.clear();
                    self.focus_request = Some(FocusTarget::Search);
                    self.announce(format!("Búsqueda borrada. {}.", plural(self.visible().len(), "juego", "juegos")), false);
                }
                Screen::List => {}
            }
        }

        // Teclas dentro de la lista de juegos
        if self.screen != Screen::List {
            return;
        }
        let focused = ctx.memory(|m| m.focused());
        let Some(pos) = focused.and_then(|f| self.list_ids.iter().position(|(id, _)| *id == f)) else {
            return;
        };
        let n = self.list_ids.len();
        let mut target = None;
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::Home) {
                target = Some(0);
            } else if i.consume_key(Modifiers::NONE, Key::End) {
                target = Some(n - 1);
            } else if i.consume_key(Modifiers::NONE, Key::PageDown) {
                target = Some((pos + 10).min(n - 1));
            } else if i.consume_key(Modifiers::NONE, Key::PageUp) {
                target = Some(pos.saturating_sub(10));
            }
        });
        if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Enter)) {
            let id = self.games[self.list_ids[pos].1].id.clone();
            self.launch(&id);
        }
        // Búsqueda por primera letra, como en las listas de Windows
        let typed: Option<char> = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                Event::Text(t) => t.chars().next().filter(|c| c.is_alphanumeric()),
                _ => None,
            })
        });
        if let Some(c) = typed {
            let c = c.to_lowercase().next().unwrap_or(c);
            let starts = |idx: usize| {
                self.games[idx]
                    .name
                    .chars()
                    .find(|ch| ch.is_alphanumeric())
                    .and_then(|ch| ch.to_lowercase().next())
                    == Some(c)
            };
            target = (1..=n).map(|k| (pos + k) % n).find(|&k| starts(self.list_ids[k].1)).or(target);
        }
        if let Some(t) = target {
            let id = self.list_ids[t].0;
            ctx.memory_mut(|m| m.request_focus(id));
        }
    }

    // ------------------------------------------------------------ pantallas

    fn list_screen(&mut self, ui: &mut egui::Ui) {
        // Búsqueda
        ui.horizontal(|ui| {
            let label = ui.label(RichText::new("Buscar juego:").strong());
            let resp = stable(ui, "buscar", |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .id_salt("buscar")
                        .hint_text("Escribe parte del nombre")
                        .desired_width(420.0)
                        .margin(Margin::symmetric(10, 8)),
                )
            })
            .labelled_by(label.id);
            focus_ring(ui, &resp);
            if self.focus_request == Some(FocusTarget::Search) {
                resp.request_focus();
                self.focus_request = None;
            }
            if resp.changed() {
                self.search_announce_at = Some(ui.input(|i| i.time) + 0.9);
            }
            if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                self.focus_request = Some(FocusTarget::FirstGame);
                self.search_announce_at = None;
                let n = self.visible().len();
                self.announce(format!("{}.", plural(n, "resultado", "resultados")), false);
            }
        });
        ui.add_space(8.0);

        // Filtros
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Mostrar:").strong());
            for f in [Filter::All, Filter::Steam, Filter::Epic, Filter::Custom, Filter::Favorites, Filter::Recent] {
                let text = format!("{} ({})", f.name(), self.count(f));
                let resp = stable(ui, ("filtro", f.name()), |ui| ui.radio_value(&mut self.filter, f, text));
                focus_ring(ui, &resp);
                if resp.clicked() {
                    let n = self.visible().len();
                    self.announce(format!("Mostrando {}: {}.", f.name(), plural(n, "juego", "juegos")), false);
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Ordenar por:").strong());
            for (s, name) in [(Sort::Name, "Nombre"), (Sort::Recent, "Jugados recientemente")] {
                let resp = stable(ui, ("orden", name), |ui| ui.radio_value(&mut self.sort, s, name));
                focus_ring(ui, &resp);
                if resp.clicked() {
                    self.announce(format!("Ordenado por {}.", name.to_lowercase()), false);
                }
            }
        });
        ui.add_space(10.0);

        // Lista
        let visible = self.visible();
        ui.label(
            RichText::new(format!("Lista de juegos: {}", plural(visible.len(), "resultado", "resultados")))
                .size(22.0)
                .strong(),
        );
        ui.add_space(4.0);
        let footer_h = 64.0;
        let mut ids = Vec::with_capacity(visible.len());
        let mut open_details = None;
        egui::ScrollArea::vertical()
            .id_salt("lista")
            .max_height((ui.available_height() - footer_h).max(120.0))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                let total = visible.len();
                for (pos, &idx) in visible.iter().enumerate() {
                    let g = &self.games[idx];
                    // El nombre va primero para que el lector lo diga de inmediato.
                    let text = format!("{}  —  {}.  {} de {}", g.name, self.summary(g), pos + 1, total);
                    let resp = stable(ui, ("juego", &g.id), |ui| {
                        ui.add(
                            egui::Button::new(RichText::new(text).size(19.0))
                                .min_size(Vec2::new(ui.available_width(), 46.0))
                                .fill(BUTTON),
                        )
                    });
                    focus_ring(ui, &resp);
                    let wants_focus = match &self.focus_request {
                        Some(FocusTarget::Game(id)) => *id == g.id,
                        Some(FocusTarget::FirstGame) => pos == 0,
                        _ => false,
                    };
                    if wants_focus {
                        resp.request_focus();
                        resp.scroll_to_me(Some(Align::Center));
                        self.focus_request = None;
                    }
                    if resp.gained_focus() {
                        resp.scroll_to_me(Some(Align::Center));
                    }
                    if resp.clicked() {
                        open_details = Some(g.id.clone());
                    }
                    ids.push((resp.id, idx));
                }
                if total == 0 {
                    ui.label(RichText::new("No hay juegos que coincidan.").color(SOFT));
                }
            });
        self.list_ids = ids;
        if matches!(self.focus_request, Some(FocusTarget::FirstGame)) {
            self.focus_request = None; // lista vacía
        }
        if let Some(id) = open_details {
            self.screen = Screen::Details(id);
            self.focus_request = Some(FocusTarget::Play);
        }

        // Pie
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if big_button(ui, "Añadir juego").clicked() {
                self.form = GameForm::default();
                self.screen = Screen::Form;
                self.focus_request = Some(FocusTarget::FormFirst);
                self.announce("Añadir juego. Elige si es un programa, un juego de emulador o una carpeta de juegos.", false);
            }
            if big_button(ui, "Recargar biblioteca").clicked() {
                self.rescan();
                self.announce(format!("Biblioteca recargada: {} juegos.", self.games.len()), false);
            }
            if big_button(ui, "Ayuda (F1)").clicked() {
                self.show_help = !self.show_help;
                if self.show_help {
                    self.announce(HELP, true);
                }
            }
            if big_button(ui, "Abrir el launcher visual").clicked() {
                self.open_visual_launcher();
            }
        });
    }

    fn details_screen(&mut self, ui: &mut egui::Ui, id: &str) {
        let Some(g) = self.games.iter().find(|g| g.id == id).cloned() else {
            self.screen = Screen::List;
            return;
        };
        let is_fav = self.config.favorites.contains(&g.id);
        let is_hidden = self.config.hidden.contains(&g.id);

        ui.label(RichText::new(&g.name).size(30.0).strong());
        ui.label(RichText::new(self.summary(&g)).color(SOFT));
        ui.add_space(12.0);

        let verb = g.update.map_or("Jugar", |u| u.action());
        let play = big_button(ui, &format!("{verb} {}", g.name));
        if self.focus_request == Some(FocusTarget::Play) {
            play.request_focus();
            self.focus_request = None;
        }
        if play.clicked() {
            self.launch(&g.id);
        }
        ui.add_space(10.0);

        // Información en un cuadro de texto: es enfocable y se puede leer línea a línea.
        let mut info = vec![format!("Tienda: {}.", client_name(g.source))];
        if let Some(dev) = &g.developer {
            info.push(format!("Desarrollador: {dev}."));
        }
        info.push(match self.last_played(&g) {
            Some(t) => format!("Última vez jugado: {}.", relative_time(t)),
            None => "Todavía no lo has jugado.".into(),
        });
        if let Some(size) = g.size_bytes {
            info.push(format!("Tamaño: {}.", format_size(size)));
        }
        info.push(match &g.achievements {
            Some(a) => format!("Logros: {} de {} desbloqueados.", a.unlocked, a.total()),
            None => "Logros: no disponibles para este juego.".into(),
        });
        if let Some(desc) = &g.description {
            info.push(format!("Descripción: {desc}"));
        }
        let mut text = info.join("\n");
        let label = ui.label(RichText::new("Información del juego:").strong());
        let resp = stable(ui, "informacion", |ui| {
            ui.add(
                egui::TextEdit::multiline(&mut text)
                    .id_salt("informacion")
                    .desired_width(f32::INFINITY)
                    .desired_rows(6)
                    .margin(Margin::symmetric(10, 8)),
            )
        })
        .labelled_by(label.id);
        focus_ring(ui, &resp);
        ui.add_space(10.0);

        ui.horizontal_wrapped(|ui| {
            if g.achievements.is_some() && big_button(ui, "Ver logros").clicked() {
                self.screen = Screen::Achievements(g.id.clone());
                self.focus_request = Some(FocusTarget::FirstAchievement);
            }
            let fav_text = if is_fav { "Quitar de Mi lista" } else { "Añadir a Mi lista" };
            if big_button(ui, fav_text).clicked() {
                self.toggle_favorite(&g.id);
            }
            if g.install_dir.is_some() && big_button(ui, "Abrir carpeta del juego").clicked() {
                if let Some(dir) = &g.install_dir {
                    match open::that(dir) {
                        Ok(()) => self.announce("Carpeta abierta.", false),
                        Err(e) => self.announce(format!("No se pudo abrir la carpeta: {e}"), true),
                    }
                }
            }
            if let Some(custom) = g.custom.clone() {
                if big_button(ui, "Editar juego").clicked() {
                    self.form = GameForm::from_game(&custom);
                    self.screen = Screen::Form;
                    self.focus_request = Some(FocusTarget::FormFirst);
                    self.announce(format!("Editando {}.", g.name), false);
                }
                if big_button(ui, "Quitar de la biblioteca").clicked() {
                    self.screen = Screen::ConfirmRemove(g.id.clone());
                    self.focus_request = Some(FocusTarget::Back);
                }
            }
            let hide_text = if is_hidden { "Volver a mostrar en la lista" } else { "Ocultar de la lista" };
            if big_button(ui, hide_text).clicked() {
                if is_hidden {
                    self.config.hidden.remove(&g.id);
                    self.announce(format!("{} se mostrará en la lista.", g.name), false);
                } else {
                    self.config.hidden.insert(g.id.clone());
                    self.announce(format!("{} ocultado de la lista.", g.name), false);
                }
                self.config.save();
            }
            if big_button(ui, "Volver a la lista (Escape)").clicked() {
                self.screen = Screen::List;
                self.focus_request = Some(FocusTarget::Game(g.id.clone()));
            }
        });
    }

    fn achievements_screen(&mut self, ui: &mut egui::Ui, id: &str) {
        let found = self.games.iter().find(|g| g.id == id).and_then(|g| Some((g.name.clone(), g.achievements.clone()?)));
        let Some((name, data)) = found else {
            self.screen = Screen::Details(id.to_string());
            return;
        };
        ui.label(RichText::new(format!("Logros de {name}")).size(26.0).strong());
        ui.label(format!("{} de {} desbloqueados.", data.unlocked, data.total()));
        if big_button(ui, "Volver a los detalles (Escape)").clicked() {
            self.screen = Screen::Details(id.to_string());
            self.focus_request = Some(FocusTarget::Play);
        }
        ui.add_space(8.0);
        egui::ScrollArea::vertical().id_salt("logros").auto_shrink([false, true]).show(ui, |ui| {
            let total = data.total();
            for (n, a) in data.list.iter().enumerate() {
                let state = match (a.unlocked, a.unlocked_at) {
                    (true, Some(t)) => format!("desbloqueado {}", relative_time(t)),
                    (true, None) => "desbloqueado".into(),
                    (false, _) => "pendiente".into(),
                };
                let text = format!("{}, {state}. {}  {} de {total}", a.title(), a.detail(), n + 1);
                let resp = stable(ui, ("logro", n), |ui| {
                    ui.add(
                        egui::Button::new(RichText::new(text).size(18.0))
                            .wrap()
                            .min_size(Vec2::new(ui.available_width(), 46.0))
                            .fill(BUTTON),
                    )
                });
                focus_ring(ui, &resp);
                if n == 0 && self.focus_request == Some(FocusTarget::FirstAchievement) {
                    resp.request_focus();
                    self.focus_request = None;
                }
                if resp.gained_focus() {
                    resp.scroll_to_me(Some(Align::Center));
                }
            }
        });
    }

    fn form_screen(&mut self, ui: &mut egui::Ui) {
        let editing = self.form.editing.is_some();
        let first = self.focus_request == Some(FocusTarget::FormFirst);
        if first {
            self.focus_request = None;
        }
        ui.label(RichText::new(if editing { "Editar juego" } else { "Añadir juego" }).size(26.0).strong());

        if !editing {
            ui.label(RichText::new("Tipo de juego:").strong());
            ui.horizontal_wrapped(|ui| {
                for (n, (mode, text)) in [
                    (FormMode::Program, "Programa"),
                    (FormMode::Rom, "Juego de emulador"),
                    (FormMode::Folder, "Carpeta de juegos"),
                ]
                .into_iter()
                .enumerate()
                {
                    let resp = stable(ui, ("tipo", text), |ui| ui.radio_value(&mut self.form.mode, mode, text));
                    focus_ring(ui, &resp);
                    if first && n == 0 {
                        resp.request_focus();
                    }
                    if resp.clicked() {
                        self.form.error = None;
                        self.announce(format!("Tipo: {text}."), false);
                    }
                }
            });
        }
        let help = match self.form.mode {
            FormMode::Program => "Un .exe, un acceso directo o un archivo .bat de cualquier lugar.",
            FormMode::Rom => "Un juego (ROM o imagen de disco) que se abre con su emulador.",
            FormMode::Folder => "Añade de una vez todos los juegos de una carpeta con el mismo emulador.",
        };
        ui.label(RichText::new(help).color(SOFT));
        ui.add_space(6.0);

        let exe_label = if self.form.mode == FormMode::Program { "Programa" } else { "Emulador" };
        let pick_exe = || {
            rfd::FileDialog::new()
                .set_title(exe_label)
                .add_filter("Programas", &["exe", "lnk", "bat", "cmd", "url"])
                .add_filter("Todos los archivos", &["*"])
                .pick_file()
        };
        if labeled_field(ui, "exe", exe_label, &mut self.form.exe, "Ruta del archivo", Some(&pick_exe), first && editing) {
            self.form.apply_preset();
            if self.form.mode != FormMode::Program {
                let emu = preset_for(&self.form.exe).map(|p| p.emulator);
                self.announce(
                    match emu {
                        Some(e) => format!("Plantilla de {e} aplicada a los argumentos."),
                        None => "Emulador elegido.".to_string(),
                    },
                    false,
                );
            }
        }
        match self.form.mode {
            FormMode::Rom => {
                let pick = || rfd::FileDialog::new().set_title("Juego (ROM o imagen de disco)").pick_file();
                labeled_field(ui, "rom", "Juego", &mut self.form.rom, "Ruta de la ROM o imagen", Some(&pick), false);
            }
            FormMode::Folder => {
                let pick = || rfd::FileDialog::new().set_title("Carpeta con los juegos").pick_folder();
                labeled_field(ui, "carpeta", "Carpeta", &mut self.form.folder, "Ruta de la carpeta", Some(&pick), false);
                labeled_field(ui, "extensiones", "Extensiones", &mut self.form.extensions, "iso, cue, z64", None, false);
            }
            FormMode::Program => {}
        }
        if self.form.mode != FormMode::Folder {
            labeled_field(ui, "nombre", "Nombre", &mut self.form.name, "Opcional: se usa el nombre del archivo", None, false);
        }
        let args_hint = if self.form.mode == FormMode::Program { "Opcional" } else { "{rom} es la ruta del juego" };
        labeled_field(ui, "argumentos", "Argumentos", &mut self.form.args, args_hint, None, false);

        if let Some(error) = self.form.error.clone() {
            ui.add_space(6.0);
            ui.label(RichText::new(format!("Error: {error}")).color(Color32::from_rgb(255, 140, 130)));
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if big_button(ui, if editing { "Guardar cambios" } else { "Añadir a la biblioteca" }).clicked() {
                match self.form.build(&self.config.custom_games) {
                    Ok(games) => self.save_custom(games),
                    Err(error) => {
                        self.form.error = Some(error.clone());
                        self.announce(format!("Error: {error}"), true);
                    }
                }
            }
            if big_button(ui, "Cancelar (Escape)").clicked() {
                self.screen = if let Some(id) = self.form.editing.clone() { Screen::Details(id) } else { Screen::List };
                self.focus_request = Some(if editing { FocusTarget::Play } else { FocusTarget::Search });
            }
        });
    }

    fn save_custom(&mut self, games: Vec<CustomGame>) {
        let first = games.first().map(|g| g.id.clone());
        let count = games.len();
        let name = games.first().map(|g| g.name.clone()).unwrap_or_default();
        for game in games {
            match self.config.custom_games.iter().position(|g| g.id == game.id) {
                Some(pos) => self.config.custom_games[pos] = game,
                None => self.config.custom_games.push(game),
            }
        }
        self.config.save();
        self.rescan();
        self.screen = Screen::List;
        self.focus_request = first.map(FocusTarget::Game);
        self.announce(
            if count == 1 { format!("{name} añadido a tu biblioteca.") } else { format!("{count} juegos añadidos a tu biblioteca.") },
            true,
        );
    }

    fn confirm_remove_screen(&mut self, ui: &mut egui::Ui, id: &str) {
        let Some(name) = self.games.iter().find(|g| g.id == id).map(|g| g.name.clone()) else {
            self.screen = Screen::List;
            return;
        };
        ui.label(RichText::new(format!("¿Quitar {name} de la biblioteca?")).size(26.0).strong());
        ui.label("Solo se quita de PeanutCatLauncher. No se borra nada de tu PC.");
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let back = big_button(ui, "No, volver");
            if self.focus_request == Some(FocusTarget::Back) {
                back.request_focus();
                self.focus_request = None;
            }
            if back.clicked() {
                self.screen = Screen::Details(id.to_string());
                self.focus_request = Some(FocusTarget::Play);
            }
            if big_button(ui, "Sí, quitar").clicked() {
                self.config.custom_games.retain(|g| g.id != id);
                self.config.favorites.remove(id);
                self.config.hidden.remove(id);
                self.config.custom_covers.remove(id);
                self.config.custom_banners.remove(id);
                self.config.last_launched.remove(id);
                self.config.save();
                self.rescan();
                self.screen = Screen::List;
                self.focus_request = Some(FocusTarget::Search);
                self.announce(format!("{name} quitado de la biblioteca."), true);
            }
        });
    }

    fn open_visual_launcher(&mut self) {
        let exe = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("PeanutCatLauncher.exe")))
            .filter(|p| p.is_file());
        match exe.map(std::process::Command::new).map(|mut c| c.spawn()) {
            Some(Ok(_)) => self.announce("Abriendo el launcher visual.", false),
            _ => self.announce("No encontré el launcher visual junto a esta aplicación.", true),
        }
    }
}

impl eframe::App for AccessibleApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_art();
        self.refresh_on_focus(ui.ctx());
        self.handle_keys(ui.ctx());

        if !self.started {
            self.started = true;
            let n = self.count(Filter::All);
            self.announce(
                format!(
                    "PeanutCatLauncher Accesible. {n} juegos. Escribe para buscar o pulsa Tab para ir a la lista. F1 para la ayuda."
                ),
                false,
            );
        }
        // Anunciar resultados un momento después de dejar de escribir
        if let Some(at) = self.search_announce_at {
            let now = ui.input(|i| i.time);
            if now >= at {
                self.search_announce_at = None;
                let n = self.visible().len();
                let msg = if self.search.trim().is_empty() {
                    format!("{}.", plural(n, "juego", "juegos"))
                } else {
                    format!("{} para {}.", plural(n, "resultado", "resultados"), self.search.trim())
                };
                self.announce(msg, false);
            } else {
                ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(at - now));
            }
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(Margin::symmetric(28, 20)))
            .show(ui, |ui| {
                ui.label(RichText::new("PeanutCatLauncher Accesible").size(30.0).strong());

                // Región en vivo: el lector de pantalla anuncia cada cambio de este texto.
                egui::Frame::new()
                    .fill(PANEL)
                    .corner_radius(6)
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        let resp = ui.add(egui::Label::new(RichText::new(&self.announcement).color(TEXT)).wrap());
                        let live = if self.assertive { accesskit::Live::Assertive } else { accesskit::Live::Polite };
                        ui.ctx().accesskit_node_builder(resp.id, |node| node.set_live(live));
                    });
                if self.show_help {
                    ui.add(egui::Label::new(RichText::new(HELP).color(SOFT).size(16.0)).wrap());
                }
                for w in &self.warnings {
                    ui.label(RichText::new(format!("Aviso: {w}")).color(SOFT));
                }
                ui.add_space(12.0);

                match self.screen.clone() {
                    Screen::List => self.list_screen(ui),
                    Screen::Details(id) => self.details_screen(ui, &id),
                    Screen::Achievements(id) => self.achievements_screen(ui, &id),
                    Screen::Form => self.form_screen(ui),
                    Screen::ConfirmRemove(id) => self.confirm_remove_screen(ui, &id),
                }
            });
    }
}

// ------------------------------------------------------------ apariencia

/// Dibuja `add` dentro de un `Ui` con identificador absoluto: así el control conserva el foco
/// del teclado aunque aparezcan o desaparezcan otros elementos antes que él.
fn stable<R>(ui: &mut egui::Ui, key: impl std::hash::Hash + std::fmt::Debug, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope_builder(egui::UiBuilder::new().scope_id(Id::unique(("pcl-accesible", key))), add).inner
}

/// Botón grande con un id fijo (derivado del texto), para que el foco no se pierda
/// cuando aparecen o desaparecen otros elementos de la pantalla.
fn big_button(ui: &mut egui::Ui, text: &str) -> Response {
    let resp = stable(ui, ("boton", text), |ui| {
        ui.add(egui::Button::new(RichText::new(text).size(19.0)).fill(BUTTON).min_size(Vec2::new(0.0, 44.0)))
    });
    focus_ring(ui, &resp);
    resp
}

/// Borde amarillo grueso alrededor del control con el foco del teclado.
fn focus_ring(ui: &egui::Ui, resp: &Response) {
    if resp.has_focus() {
        ui.painter().rect_stroke(resp.rect.expand(3.0), CornerRadius::same(6), Stroke::new(3.0, FOCUS), StrokeKind::Outside);
    }
}

fn setup_style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, FontId::new(30.0, FontFamily::Proportional)),
            (TextStyle::Body, FontId::new(19.0, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(19.0, FontFamily::Proportional)),
            (TextStyle::Small, FontId::new(15.0, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(17.0, FontFamily::Monospace)),
        ]
        .into();
        style.spacing.item_spacing = Vec2::new(12.0, 10.0);
        style.spacing.button_padding = Vec2::new(14.0, 8.0);
        style.spacing.interact_size.y = 36.0;
        let v = &mut style.visuals;
        v.panel_fill = BG;
        v.window_fill = PANEL;
        v.extreme_bg_color = Color32::from_rgb(18, 18, 22);
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = Color32::from_rgb(60, 90, 200);
        v.selection.stroke = Stroke::new(2.0, FOCUS);
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
            w.corner_radius = CornerRadius::same(6);
        }
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(120, 120, 130));
        v.widgets.hovered.bg_stroke = Stroke::new(2.0, TEXT);
        v.widgets.inactive.weak_bg_fill = BUTTON;
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(60, 60, 70);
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

/// Campo de texto con su etiqueta y, opcionalmente, un botón para elegir un archivo.
/// Devuelve `true` si el valor se eligió con el botón.
fn labeled_field(
    ui: &mut egui::Ui,
    salt: &str,
    label: &str,
    value: &mut String,
    hint: &str,
    pick: Option<&dyn Fn() -> Option<std::path::PathBuf>>,
    focus: bool,
) -> bool {
    let mut picked = false;
    let caption = ui.label(RichText::new(format!("{label}:")).strong());
    ui.horizontal(|ui| {
        let resp = stable(ui, ("campo", salt), |ui| {
            ui.add(
                egui::TextEdit::singleline(value)
                    .hint_text(hint)
                    .desired_width(520.0)
                    .margin(Margin::symmetric(10, 8)),
            )
        })
        .labelled_by(caption.id);
        focus_ring(ui, &resp);
        if focus {
            resp.request_focus();
        }
        if let Some(pick) = pick {
            if big_button(ui, &format!("Elegir {}…", label.to_lowercase())).clicked() {
                if let Some(path) = pick() {
                    *value = path.to_string_lossy().to_string();
                    picked = true;
                }
            }
        }
    });
    picked
}

fn relative_time(t: u64) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let diff = now.saturating_sub(t);
    match diff {
        0..60 => "hace un momento".into(),
        60..3600 => format!("hace {}", plural((diff / 60) as usize, "minuto", "minutos")),
        3600..86400 => format!("hace {}", plural((diff / 3600) as usize, "hora", "horas")),
        86400..172800 => "ayer".into(),
        172800..2592000 => format!("hace {}", plural((diff / 86400) as usize, "día", "días")),
        2592000..31536000 => format!("hace {}", plural((diff / 2592000) as usize, "mes", "meses")),
        _ => format!("hace {}", plural((diff / 31536000) as usize, "año", "años")),
    }
}

/// Frase que se anuncia cuando cambia el estado de actualización de un juego.
fn update_news(name: &str, before: Option<UpdateState>, after: Option<UpdateState>) -> Option<String> {
    match (before, after) {
        (a, b) if a == b => None,
        (_, None) => Some(format!("{name} ya está actualizado.")),
        (_, Some(state)) => Some(format!("{name}: {}.", state.description())),
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {many}") }
}

fn format_size(bytes: u64) -> String {
    let gb = bytes as f64 / 1_073_741_824.0;
    if gb >= 1.0 {
        format!("{:.1} gigabytes", gb).replace('.', ",")
    } else {
        format!("{:.0} megabytes", bytes as f64 / 1_048_576.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn announces_update_changes() {
        let pending = Some(UpdateState::Pending);
        assert_eq!(update_news("Terraria", pending, pending), None);
        assert_eq!(update_news("Terraria", pending, None).unwrap(), "Terraria ya está actualizado.");
        assert_eq!(update_news("Terraria", None, pending).unwrap(), "Terraria: actualización pendiente.");
    }
}
