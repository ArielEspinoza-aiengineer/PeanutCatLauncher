//! Vista "cine": barra de navegación, banner en carrusel con el juego destacado,
//! mosaicos de tiendas y filas horizontales de portadas apaisadas.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::time::Duration;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Id, Layout, Order, Pos2, Rect, RichText, Sense,
    Stroke, StrokeKind, UiBuilder, Vec2,
    text::{LayoutJob, TextFormat, TextWrapping},
};

use super::*;
use crate::icons;

const CBG: Color32 = Color32::from_rgb(14, 15, 21);
const TILE: Color32 = Color32::from_rgb(44, 46, 56);
const SOFT: Color32 = Color32::from_rgb(200, 202, 210);
const DIM: Color32 = Color32::from_rgb(150, 153, 165);
const SIDE: f32 = 56.0;
const LCARD: Vec2 = Vec2::new(290.0, 163.0);
const ZOOM: f32 = 0.08;
const BAR_H: f32 = 64.0;
const HERO_SECS: f64 = 9.0;
const GIB: u64 = 1_073_741_824;

/// Desplazamiento animado de una fila (al pulsar las flechas).
#[derive(Clone, Copy)]
pub(super) struct RowAnim {
    from: f32,
    to: f32,
    start: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum Icon {
    Home,
    Star,
    StarFill,
    Clock,
    Steam,
    Epic,
    Grid,
    Custom,
}

impl LauncherApp {
    pub(super) fn cinema_ui(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let visible = self.visible_games();
        let searching = !self.search.trim().is_empty();

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(CBG))
            .show(ui, |ui| {
                let panel = ui.max_rect();
                let mut area = egui::ScrollArea::vertical().auto_shrink(false).id_salt("cinema");
                if std::mem::take(&mut self.scroll_to_top) {
                    area = area.vertical_scroll_offset(0.0);
                }
                let out = area.show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    if searching {
                        ui.add_space(BAR_H + 24.0);
                        self.results(ui, &visible, actions);
                    } else {
                        self.hero(ui, &visible, actions);
                        for (title, ids) in self.rows(&visible) {
                            self.row(ui, &title, &ids, actions);
                        }
                        if visible.is_empty() {
                            ui.add_space(40.0);
                            ui.vertical_centered(|ui| {
                                ui.label(RichText::new("No hay juegos en esta sección").size(18.0).color(DIM));
                            });
                        }
                    }
                    signature(ui, SIDE);
                });
                self.cinema_scroll = out.state.clamped_offset().y;
                self.nav_bar(ui.ctx(), panel);
            });
    }

    /// Juegos que rotan en el banner (o solo el seleccionado).
    fn hero_list(&self, visible: &[usize]) -> Vec<usize> {
        if let Some(sel) = self.selected.as_deref() {
            if let Some(i) = visible.iter().copied().find(|&i| self.games[i].id == sel) {
                return vec![i];
            }
        }
        let mut list: Vec<usize> = visible.to_vec();
        list.sort_by_key(|&i| {
            let g = &self.games[i];
            (Reverse(self.config.favorites.contains(&g.id)), Reverse(self.last_played(g)))
        });
        list.truncate(6);
        list
    }

    fn rows(&self, visible: &[usize]) -> Vec<(String, Vec<usize>)> {
        let mut by_name = visible.to_vec();
        by_name.sort_by_key(|&i| self.games[i].name.to_lowercase());
        let pick = |f: &dyn Fn(&Game) -> bool| -> Vec<usize> {
            by_name.iter().copied().filter(|&i| f(&self.games[i])).collect()
        };

        let mut recent: Vec<usize> = pick(&|g| self.last_played(g).is_some());
        recent.sort_by_key(|&i| Reverse(self.last_played(&self.games[i])));
        recent.truncate(20);

        let mut heavy: Vec<usize> = pick(&|g| g.size_bytes.unwrap_or(0) >= 20 * GIB);
        heavy.sort_by_key(|&i| Reverse(self.games[i].size_bytes));

        let rows = vec![
            ("Seguir jugando".to_string(), recent),
            ("Mi lista".to_string(), pick(&|g| self.config.favorites.contains(&g.id))),
            ("Juegos de Steam".to_string(), pick(&|g| g.source == Source::Steam)),
            ("Juegos de Epic Games".to_string(), pick(&|g| g.source == Source::Epic)),
            ("Mis juegos".to_string(), pick(&|g| g.source == Source::Custom)),
            (
                "Para una partida rápida".to_string(),
                pick(&|g| g.size_bytes.is_some_and(|s| s < 2 * GIB)),
            ),
            ("Los más pesados".to_string(), heavy),
        ];
        rows.into_iter().filter(|(_, ids)| !ids.is_empty()).collect()
    }

    // ------------------------------------------------------------ banner

    fn hero(&mut self, ui: &mut egui::Ui, visible: &[usize], actions: &mut Vec<Action>) {
        let w = ui.available_width();
        let tile_w = (w - SIDE * 2.0 - 16.0 * 5.0) / 6.0;
        let tile_h = (tile_w * 0.56).clamp(90.0, 170.0);
        let h = (w * 0.50).clamp(470.0, 760.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h + tile_h * 0.35), Sense::hover());
        let hero_rect = Rect::from_min_size(rect.min, Vec2::new(w, h));
        let painter = ui.painter_at(rect);

        // Carrusel
        let list = self.hero_list(visible);
        let now = ui.input(|i| i.time);
        if list.len() > 1 {
            if now - self.hero_since > HERO_SECS {
                self.hero_idx = (self.hero_idx + 1) % list.len();
                self.hero_since = now;
            }
            let wait = (HERO_SECS - (now - self.hero_since)).max(0.1);
            ui.ctx().request_repaint_after(Duration::from_secs_f64(wait));
        }
        self.hero_idx %= list.len().max(1);
        let Some(&idx) = list.get(self.hero_idx) else {
            let (title, hint) = match self.filter {
                Filter::Favorites => ("Tu lista está vacía", "Pulsa + en cualquier juego para añadirlo a Mi lista."),
                Filter::Recent => ("Aún no has jugado nada", "Los juegos que abras aparecerán aquí."),
                Filter::Custom => ("Aún no has añadido juegos", "Pulsa «Añadir juego» para agregar un .exe o un juego de emulador."),
                _ => ("No hay juegos aquí", "Prueba con otra tienda o pulsa Recargar en la vista Cuadrícula."),
            };
            let c = Pos2::new(hero_rect.center().x, hero_rect.min.y + h * 0.42);
            painter.text(c, Align2::CENTER_CENTER, title, FontId::proportional(34.0), Color32::WHITE);
            painter.text(c + Vec2::new(0.0, 40.0), Align2::CENTER_CENTER, hint, FontId::proportional(16.0), DIM);
            self.store_pill(ui, Pos2::new(hero_rect.center().x, hero_rect.min.y + BAR_H + 34.0));
            self.store_tiles(ui, rect, tile_w, tile_h);
            return;
        };
        let game = self.games[idx].clone();

        // Fondo: banner grande, o portada a la derecha si no hay banner
        let heroes = hero_candidates(&game, &self.config);
        match load_image(ui.ctx(), &mut self.cover_attempt, &format!("hero:{}", game.id), &heroes) {
            Img::Ready(tex) => paint_image_cover(ui, tex, hero_rect, CornerRadius::ZERO),
            _ => {
                let covers = cover_candidates(&game, &self.config);
                match load_image(ui.ctx(), &mut self.cover_attempt, &game.id, &covers) {
                    // Una imagen apaisada se usa como fondo, no como póster.
                    Img::Ready(tex) if tex.size.x / tex.size.y > 1.2 => paint_image_cover(ui, tex, hero_rect, CornerRadius::ZERO),
                    Img::Ready(tex) => {
                        draw_placeholder_bg(&painter, hero_rect, &game.name, CornerRadius::ZERO);
                        // Póster vertical a la derecha, debajo de la barra y del selector de tienda.
                        let aspect = tex.size.x / tex.size.y;
                        let top = hero_rect.min.y + BAR_H + 80.0;
                        let mut ch = (hero_rect.max.y - tile_h * 0.65 - 40.0 - top).clamp(160.0, h * 0.7);
                        let mut cw = ch * aspect;
                        if cw > w * 0.3 {
                            cw = w * 0.3;
                            ch = cw / aspect;
                        }
                        let r = Rect::from_min_size(Pos2::new(hero_rect.max.x - cw - w * 0.1, top), Vec2::new(cw, ch));
                        egui::Image::from_texture(tex).corner_radius(10).paint_at(ui, r);
                    }
                    _ => draw_placeholder_bg(&painter, hero_rect, &game.name, CornerRadius::ZERO),
                }
            }
        }

        // Degradados
        let left = Rect::from_min_max(hero_rect.min, Pos2::new(hero_rect.min.x + w * 0.58, hero_rect.max.y));
        gradient(&painter, left, true, CBG.gamma_multiply(0.94), Color32::TRANSPARENT);
        let top = Rect::from_min_max(hero_rect.min, Pos2::new(hero_rect.max.x, hero_rect.min.y + 150.0));
        gradient(&painter, top, false, Color32::from_black_alpha(190), Color32::TRANSPARENT);
        let bottom = Rect::from_min_max(Pos2::new(hero_rect.min.x, hero_rect.max.y - h * 0.38), hero_rect.max);
        gradient(&painter, bottom, false, Color32::TRANSPARENT, CBG);
        painter.rect_filled(Rect::from_min_max(Pos2::new(rect.min.x, hero_rect.max.y), rect.max), 0, CBG);

        // Selector de tienda (pastilla)
        self.store_pill(ui, Pos2::new(hero_rect.center().x, hero_rect.min.y + BAR_H + 34.0));

        // Contenido de la izquierda (de abajo hacia arriba, por encima de los mosaicos)
        let x = hero_rect.min.x + SIDE;
        let text_w = (w * 0.36).max(340.0);
        let buttons_y = hero_rect.max.y - tile_h * 0.65 - 64.0;

        let desc_galley = game.description.as_ref().map(|d| {
            let mut job = LayoutJob::single_section(
                d.clone(),
                TextFormat { font_id: FontId::proportional(16.0), color: Color32::WHITE, ..Default::default() },
            );
            job.wrap = TextWrapping { max_width: text_w, max_rows: 3, ..Default::default() };
            ui.painter().layout_job(job)
        });
        let desc_h = desc_galley.as_ref().map_or(0.0, |g| g.size().y + 14.0);
        let meta_y = buttons_y - desc_h - 30.0;

        // Meta: tienda · desarrollador · tamaño
        let mut meta = vec![client_name(game.source).to_string()];
        if let Some(dev) = &game.developer {
            meta.push(dev.clone());
        }
        if let Some(s) = game.size_bytes {
            meta.push(format_size(s));
        }
        if let Some(a) = &game.achievements {
            meta.push(format!("{} de {} logros", a.unlocked, a.total()));
        }
        painter.text(Pos2::new(x, meta_y), Align2::LEFT_TOP, meta.join("  •  "), FontId::proportional(13.0), SOFT);
        if let Some(g) = desc_galley {
            painter.galley(Pos2::new(x, meta_y + 24.0), g, Color32::WHITE);
        }

        // Logo o título
        let logo_bottom = meta_y - 16.0;
        let max_logo = Vec2::new((w * 0.30).min(440.0), (h * 0.22).min(170.0));
        let logos: Vec<&str> = game.logos.iter().map(String::as_str).collect();
        let logo_top = match load_image(ui.ctx(), &mut self.cover_attempt, &format!("logo:{}", game.id), &logos) {
            Img::Ready(tex) => {
                let scale = (max_logo.x / tex.size.x).min(max_logo.y / tex.size.y);
                let size = tex.size * scale;
                let r = Rect::from_min_size(Pos2::new(x, logo_bottom - size.y), size);
                egui::Image::from_texture(tex).paint_at(ui, r);
                r.min.y
            }
            _ => {
                let mut job = LayoutJob::single_section(
                    game.name.clone(),
                    TextFormat { font_id: FontId::proportional(48.0), color: Color32::WHITE, ..Default::default() },
                );
                job.wrap = TextWrapping { max_width: text_w, max_rows: 2, ..Default::default() };
                let galley = ui.painter().layout_job(job);
                let top = logo_bottom - galley.size().y;
                painter.galley(Pos2::new(x, top), galley, Color32::WHITE);
                top
            }
        };

        // Etiqueta blanca encima del logo
        let tag = if self.config.favorites.contains(&game.id) {
            "En mi lista".to_string()
        } else {
            match self.last_played(&game) {
                Some(t) => format!("Jugado {}", relative_time(t)),
                None => "Sin estrenar".to_string(),
            }
        };
        let tag_galley = ui.painter().layout_no_wrap(tag, FontId::proportional(12.5), Color32::BLACK);
        let tag_rect = Rect::from_min_size(Pos2::new(x, logo_top - 34.0), tag_galley.size() + Vec2::new(14.0, 8.0));
        painter.rect_filled(tag_rect, CornerRadius::same(3), Color32::from_white_alpha(240));
        painter.galley(tag_rect.min + Vec2::new(7.0, 4.0), tag_galley, Color32::BLACK);

        // Botones
        let is_fav = self.config.favorites.contains(&game.id);
        let row = Rect::from_min_size(Pos2::new(x, buttons_y), Vec2::new(text_w + 200.0, 48.0));
        // `new_child` no ocupa espacio en el Ui padre (las filas siguen debajo del banner).
        {
            let ui = &mut ui.new_child(
                UiBuilder::new().max_rect(row).layout(Layout::left_to_right(egui::Align::Center)),
            );
            {
                ui.spacing_mut().item_spacing.x = 12.0;
                let label = game.update.map_or("JUGAR".to_string(), |u| u.action().to_uppercase());
                let (fill, ink) = if game.update.is_some() { (UPDATE_COLOR, Color32::WHITE) } else { (Color32::WHITE, Color32::BLACK) };
                let play = egui::Button::new(RichText::new(format!("        {label}  ")).size(15.0).strong().color(ink))
                    .fill(fill)
                    .corner_radius(24)
                    .min_size(Vec2::new(132.0, 44.0));
                let resp = ui.add(play).on_hover_cursor(egui::CursorIcon::PointingHand);
                let icon_x = if game.update.is_some() { 23.0 } else { 30.0 };
                main_icon(ui.painter(), game.update, resp.rect.left_center() + Vec2::new(icon_x, 0.0), 14.0, ink);
                if resp.clicked() {
                    actions.push(Action::Launch(game.id.clone()));
                }
                let (icon, hint) = if is_fav { (icons::CHECK, "Quitar de mi lista") } else { (icons::ADD, "Añadir a mi lista") };
                if round_button(ui, icon, hint) {
                    actions.push(Action::ToggleFavorite(game.id.clone()));
                }
                if game.install_dir.is_some() && round_button(ui, icons::FOLDER, "Abrir carpeta") {
                    actions.push(Action::OpenFolder(game.id.clone()));
                }
                if game.achievements.is_some() && round_button(ui, icons::TROPHY, "Ver logros") {
                    actions.push(Action::ShowAchievements(game.id.clone()));
                }
            }
        }

        // Puntos del carrusel
        if list.len() > 1 {
            let n = list.len();
            let cy = hero_rect.max.y - tile_h * 0.65 - 26.0;
            let total = (n as f32 - 1.0) * 16.0 + 22.0;
            let mut cx = hero_rect.center().x - total / 2.0;
            for i in 0..n {
                let active = i == self.hero_idx;
                let dw = if active { 22.0 } else { 6.0 };
                let dot = Rect::from_min_size(Pos2::new(cx, cy - 3.0), Vec2::new(dw, 6.0));
                let resp = ui.interact(dot.expand(5.0), ui.scope_id().with(("dot", i)), Sense::click());
                let color = if active {
                    Color32::WHITE
                } else {
                    Color32::from_white_alpha(if resp.hovered() { 200 } else { 110 })
                };
                painter.rect_filled(dot, CornerRadius::same(3), color);
                if resp.clicked() {
                    self.hero_idx = i;
                    self.hero_since = now;
                }
                cx += dw + 10.0;
            }
        }

        self.store_tiles(ui, rect, tile_w, tile_h);
    }

    /// Pastilla "Para ti | Steam | Epic Games" centrada en el banner.
    fn store_pill(&mut self, ui: &mut egui::Ui, center: Pos2) {
        let items = [(Filter::All, "Para ti"), (Filter::Steam, "Steam"), (Filter::Epic, "Epic Games"), (Filter::Custom, "Mis juegos")];
        let font = FontId::proportional(14.0);
        let widths: Vec<f32> = items
            .iter()
            .map(|(_, l)| ui.painter().layout_no_wrap(l.to_string(), font.clone(), Color32::WHITE).size().x + 36.0)
            .collect();
        let total: f32 = widths.iter().sum::<f32>() + 10.0;
        let pill = Rect::from_center_size(center, Vec2::new(total, 44.0));
        ui.painter().rect_filled(pill, CornerRadius::same(22), Color32::from_rgba_unmultiplied(40, 42, 52, 210));
        let mut x = pill.min.x + 5.0;
        for ((f, label), wdt) in items.iter().zip(widths) {
            let r = Rect::from_min_size(Pos2::new(x, pill.min.y + 5.0), Vec2::new(wdt, 34.0));
            let resp = ui.interact(r, ui.scope_id().with(("pill", *label)), Sense::click());
            let active = self.filter == *f;
            if active {
                ui.painter().rect_filled(r, CornerRadius::same(17), Color32::WHITE);
            } else if resp.hovered() {
                ui.painter().rect_filled(r, CornerRadius::same(17), Color32::from_white_alpha(30));
            }
            let color = if active { Color32::BLACK } else { Color32::WHITE };
            ui.painter().text(r.center(), Align2::CENTER_CENTER, *label, font.clone(), color);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.filter = *f;
                self.selected = None;
                self.hero_idx = 0;
            }
            x += wdt;
        }
    }

    /// Mosaicos por tienda/categoría (como los de marcas en las plataformas de streaming).
    fn store_tiles(&mut self, ui: &mut egui::Ui, area: Rect, tile_w: f32, tile_h: f32) {
        let all: Vec<usize> = (0..self.games.len())
            .filter(|&i| self.show_hidden || !self.config.hidden.contains(&self.games[i].id))
            .collect();
        let in_tile = |filter: Filter, g: &Game| match filter {
            Filter::Steam => g.source == Source::Steam,
            Filter::Epic => g.source == Source::Epic,
            Filter::Custom => g.source == Source::Custom,
            Filter::Favorites => self.config.favorites.contains(&g.id),
            Filter::Recent => self.last_played(g).is_some(),
            Filter::All => true,
        };
        let tiles = [
            (Filter::Steam, Icon::Steam, "STEAM"),
            (Filter::Epic, Icon::Epic, "EPIC GAMES"),
            (Filter::Custom, Icon::Custom, "MIS JUEGOS"),
            (Filter::Favorites, Icon::Star, "MI LISTA"),
            (Filter::Recent, Icon::Clock, "RECIENTES"),
            (Filter::All, Icon::Grid, "TODOS"),
        ];
        let tiles: Vec<(Filter, Icon, &str, Vec<usize>)> = tiles
            .into_iter()
            .map(|(f, icon, label)| {
                let ids: Vec<usize> = all.iter().copied().filter(|&i| in_tile(f, &self.games[i])).collect();
                (f, icon, label, ids)
            })
            .collect();

        let y = area.max.y - tile_h;
        for (n, (filter, icon, label, ids)) in tiles.into_iter().enumerate() {
            let base = Rect::from_min_size(
                Pos2::new(area.min.x + SIDE + n as f32 * (tile_w + 16.0), y),
                Vec2::new(tile_w, tile_h),
            );
            let resp = ui.interact(base, ui.scope_id().with(("tile", label)), Sense::click());
            let t = ui.ctx().animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.15);
            let rect = Rect::from_center_size(base.center(), base.size() * (1.0 + 0.04 * t));
            let radius = CornerRadius::same(10);

            ui.painter().rect_filled(rect.expand(4.0), CornerRadius::same(14), Color32::from_black_alpha(90));
            ui.painter().rect_filled(rect, radius, TILE);

            // Collage tenue con juegos de la categoría (distintos en cada mosaico)
            let mut ids = ids;
            let recency = |i: &usize| Reverse(self.last_played(&self.games[*i]));
            let skip = match filter {
                Filter::Steam => {
                    ids.sort_by_key(|&i| Reverse(self.games[i].size_bytes));
                    0
                }
                Filter::Recent => {
                    ids.sort_by_key(recency);
                    0
                }
                Filter::All => {
                    ids.sort_by_key(recency);
                    3
                }
                _ => 0,
            };
            let sample: Vec<usize> = ids.iter().copied().skip(skip).take(3).collect();
            if !sample.is_empty() {
                let k = sample.len() as f32;
                for (j, &i) in sample.iter().enumerate() {
                    let g = &self.games[i];
                    let cell = Rect::from_min_size(
                        Pos2::new(rect.min.x + rect.width() * j as f32 / k, rect.min.y),
                        Vec2::new(rect.width() / k, rect.height()),
                    );
                    let c = landscape_candidates(g, &self.config);
                    if let Img::Ready(tex) = load_image(ui.ctx(), &mut self.cover_attempt, &format!("land:{}", g.id), &c) {
                        let first = j == 0;
                        let last = j + 1 == sample.len();
                        let corner = CornerRadius {
                            nw: if first { 10 } else { 0 },
                            sw: if first { 10 } else { 0 },
                            ne: if last { 10 } else { 0 },
                            se: if last { 10 } else { 0 },
                        };
                        paint_image_cover(ui, tex, cell, corner);
                    }
                }
                let veil = 0.82 - 0.35 * t;
                ui.painter().rect_filled(rect, radius, TILE.gamma_multiply(veil));
            }

            // Icono + nombre
            let icon_size = (tile_h * 0.26).clamp(18.0, 34.0);
            let font = FontId::proportional((tile_h * 0.2).clamp(15.0, 28.0));
            let galley = ui.painter().layout_no_wrap(label.to_string(), font, Color32::WHITE);
            let block_w = icon_size + 10.0 + galley.size().x;
            let left = rect.center().x - block_w / 2.0;
            let icon_rect =
                Rect::from_center_size(Pos2::new(left + icon_size / 2.0, rect.center().y), Vec2::splat(icon_size));
            draw_icon(ui.painter(), icon, icon_rect, Color32::WHITE);
            ui.painter().galley(
                Pos2::new(left + icon_size + 10.0, rect.center().y - galley.size().y / 2.0),
                galley,
                Color32::WHITE,
            );
            ui.painter().text(
                rect.right_bottom() - Vec2::new(10.0, 8.0),
                Align2::RIGHT_BOTTOM,
                format!("{} juegos", ids.len()),
                FontId::proportional(11.5),
                SOFT,
            );

            let active = self.filter == filter;
            if active || t > 0.0 {
                let alpha = if active { 1.0 } else { t };
                ui.painter().rect_stroke(
                    rect,
                    radius,
                    Stroke::new(2.5, Color32::WHITE.gamma_multiply(alpha)),
                    StrokeKind::Inside,
                );
            }
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.filter = filter;
                self.selected = None;
                self.hero_idx = 0;
            }
        }
    }

    // ------------------------------------------------------------ filas

    fn row(&mut self, ui: &mut egui::Ui, title: &str, ids: &[usize], actions: &mut Vec<Action>) {
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            ui.add_space(SIDE);
            ui.label(RichText::new(title).size(19.0).strong().color(Color32::WHITE));
            ui.add_space(10.0);
            ui.label(RichText::new(format!("{}", ids.len())).size(14.0).color(DIM));
        });

        let pad = LCARD.y * ZOOM / 2.0 + 6.0;
        // Arrastrar con el ratón o Mayús + rueda también desplazan la fila.
        let mut area = egui::ScrollArea::horizontal()
            .id_salt(("row", title))
            .scroll_source(egui::scroll_area::ScrollSource::ALL)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        // Animación suave al pulsar las flechas.
        if let Some(anim) = self.row_scroll.get(title).copied() {
            let t = ((ui.input(|i| i.time) - anim.start) / 0.35).clamp(0.0, 1.0) as f32;
            let eased = 1.0 - (1.0 - t).powi(3);
            area = area.horizontal_scroll_offset(anim.from + (anim.to - anim.from) * eased);
            if t >= 1.0 {
                self.row_scroll.remove(title);
            } else {
                ui.ctx().request_repaint();
            }
        }
        let mut band: Option<Rect> = None; // franja vertical que ocupan las tarjetas
        let out = area.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                ui.add_space(SIDE);
                // Las tarjetas ampliadas se dibujan al final para quedar por encima.
                let mut zoomed = Vec::new();
                for &idx in ids {
                    let (slot, resp) =
                        ui.allocate_exact_size(Vec2::new(LCARD.x, LCARD.y + pad * 2.0), Sense::click());
                    let card = Rect::from_center_size(slot.center(), LCARD);
                    band.get_or_insert(card);
                    let t = ui.ctx().animate_bool_with_time(resp.id.with("zoom"), resp.hovered(), 0.14);
                    if t > 0.0 {
                        zoomed.push((idx, card, t));
                    } else if ui.is_rect_visible(slot) {
                        landscape_card(ui, &self.games[idx], &self.config, &mut self.cover_attempt, card, 0.0);
                    }
                    card_interaction(&resp, &self.games[idx], &self.config, actions);
                }
                ui.add_space(SIDE);

                zoomed.sort_by(|a, b| a.2.total_cmp(&b.2));
                for (idx, card, t) in zoomed {
                    let r = Rect::from_center_size(card.center(), card.size() * (1.0 + ZOOM * t));
                    landscape_card(ui, &self.games[idx], &self.config, &mut self.cover_attempt, r, t);
                }
            });
        });

        // Flechas a los lados (siempre visibles mientras quede contenido por ver).
        let view = out.inner_rect;
        let offset = out.state.clamped_offset().x;
        let max = (out.content_size.x - view.width()).max(0.0);
        if let (true, Some(band)) = (max > 1.0, band) {
            let (top, bottom) = (band.min.y, band.max.y);
            // Las flechas aparecen (con fundido) solo mientras el ratón está sobre la fila.
            let row_rect = Rect::from_min_max(Pos2::new(view.min.x, top - 12.0), Pos2::new(view.max.x, bottom + 12.0));
            let row_hovered = ui.rect_contains_pointer(row_rect);
            let reveal = ui.ctx().animate_bool_with_time(ui.scope_id().with((title, "reveal")), row_hovered, 0.18);
            let step = (view.width() - SIDE * 2.0).max(LCARD.x);
            for (left, can) in [(true, offset > 1.0), (false, offset < max - 1.0)] {
                if !can {
                    continue;
                }
                let zone = if left {
                    Rect::from_min_max(Pos2::new(view.min.x, top), Pos2::new(view.min.x + SIDE - 6.0, bottom))
                } else {
                    Rect::from_min_max(Pos2::new(view.max.x - SIDE + 6.0, top), Pos2::new(view.max.x, bottom))
                };
                if reveal <= 0.01 {
                    continue; // oculta: tampoco intercepta clics, así la portada del borde responde
                }
                let resp = ui.interact(zone, ui.scope_id().with((title, left, "arrow")), Sense::click());
                // Franja rectangular semitransparente sobre el borde de las portadas.
                let alpha = if resp.hovered() { 200.0 } else { 150.0 } * reveal;
                // Más ancha que la zona de clic para que el degradado se funda con la portada.
                let paint = if left {
                    Rect::from_min_max(zone.min, Pos2::new(zone.max.x + 34.0, zone.max.y))
                } else {
                    Rect::from_min_max(Pos2::new(zone.min.x - 34.0, zone.min.y), zone.max)
                };
                soft_strip(ui.painter(), paint, left, alpha / 255.0);
                let glyph = if left { icons::CHEVRON_LEFT } else { icons::CHEVRON_RIGHT };
                let size = if resp.hovered() { 46.0 } else { 40.0 };
                icons::paint(ui.painter(), glyph, zone.center(), size, Color32::WHITE.gamma_multiply(reveal), false);

                let label = if left { "Anteriores" } else { "Siguientes" };
                if resp.on_hover_text(label).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    let target = if left { offset - step } else { offset + step };
                    self.row_scroll.insert(
                        title.to_string(),
                        RowAnim { from: offset, to: target.clamp(0.0, max), start: ui.input(|i| i.time) },
                    );
                }
            }
        }
    }

    /// Resultados de búsqueda en cuadrícula.
    fn results(&mut self, ui: &mut egui::Ui, visible: &[usize], actions: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            ui.add_space(SIDE);
            ui.label(
                RichText::new(format!("Resultados para “{}” · {}", self.search.trim(), visible.len()))
                    .size(18.0)
                    .color(SOFT),
            );
        });
        ui.add_space(14.0);
        let width = ui.available_width() - SIDE * 2.0;
        let gap = 16.0;
        let cols = (((width + gap) / (LCARD.x + gap)).floor() as usize).max(1);
        for chunk in visible.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.add_space(SIDE);
                for &idx in chunk {
                    let (rect, resp) = ui.allocate_exact_size(LCARD, Sense::click());
                    let t = ui.ctx().animate_bool_with_time(resp.id.with("zoom"), resp.hovered(), 0.14);
                    if ui.is_rect_visible(rect) {
                        landscape_card(ui, &self.games[idx], &self.config, &mut self.cover_attempt, rect, t);
                    }
                    card_interaction(&resp, &self.games[idx], &self.config, actions);
                }
            });
            ui.add_space(gap);
        }
    }

    // ------------------------------------------------------------ barra de navegación

    fn nav_bar(&mut self, ctx: &egui::Context, panel: Rect) {
        let solid = (self.cinema_scroll / 200.0).clamp(0.0, 1.0);
        egui::Area::new(Id::unique("cinema_nav"))
            .fixed_pos(panel.min)
            .order(Order::Foreground)
            .show(ctx, |ui| {
                let rect = Rect::from_min_size(panel.min, Vec2::new(panel.width(), BAR_H));
                ui.painter().rect_filled(rect, 0, CBG.gamma_multiply(0.55 + 0.42 * solid));
                ui.painter().line_segment(
                    [rect.left_bottom(), rect.right_bottom()],
                    Stroke::new(1.0, Color32::from_white_alpha((14.0 * solid) as u8)),
                );

                // Izquierda: gato + nombre
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(Rect::from_min_size(rect.min + Vec2::new(SIDE - 8.0, 0.0), Vec2::new(320.0, BAR_H)))
                        .layout(Layout::left_to_right(egui::Align::Center)),
                    |ui| {
                        ui.add(
                            egui::Image::new(egui::include_image!("../../assets/peanut_cat.png"))
                                .fit_to_exact_size(Vec2::splat(34.0))
                                .corner_radius(17),
                        );
                        ui.add_space(6.0);
                        ui.label(RichText::new("PeanutCatLauncher").size(14.0).strong().color(Color32::WHITE));
                    },
                );

                // Centro: navegación con iconos
                let items = [
                    (Filter::All, Icon::Home, "Inicio"),
                    (Filter::Favorites, Icon::Star, "Mi lista"),
                    (Filter::Recent, Icon::Clock, "Recientes"),
                    (Filter::Steam, Icon::Steam, "Steam"),
                    (Filter::Epic, Icon::Epic, "Epic Games"),
                    (Filter::Custom, Icon::Custom, "Mis juegos"),
                ];
                let font = FontId::proportional(14.0);
                let full: Vec<f32> = items
                    .iter()
                    .map(|(_, _, l)| {
                        ui.painter().layout_no_wrap(l.to_string(), font.clone(), Color32::WHITE).size().x + 26.0
                    })
                    .collect();
                // Si los textos no caben entre el logo y el buscador, solo iconos (con tooltip).
                let left_end = rect.min.x + SIDE + 230.0;
                let right_start = rect.max.x - 610.0;
                let gap = 28.0;
                let full_total: f32 = full.iter().sum::<f32>() + gap * (items.len() as f32 - 1.0);
                let compact = rect.center().x - full_total / 2.0 < left_end
                    || rect.center().x + full_total / 2.0 > right_start;
                let widths: Vec<f32> = if compact { vec![26.0; items.len()] } else { full };
                let gap = if compact { 22.0 } else { gap };
                let total: f32 = widths.iter().sum::<f32>() + gap * (items.len() as f32 - 1.0);
                let center = if compact { (left_end + right_start) / 2.0 } else { rect.center().x };
                let mut x = center - total / 2.0;
                for ((filter, icon, label), wdt) in items.into_iter().zip(widths) {
                    let r = Rect::from_min_size(Pos2::new(x, rect.min.y + 16.0), Vec2::new(wdt, BAR_H - 32.0));
                    let resp = ui.interact(r, ui.scope_id().with(("nav", label)), Sense::click());
                    let active = self.filter == filter && self.search.is_empty();
                    let color = if active || resp.hovered() { Color32::WHITE } else { SOFT };
                    let icon_x = if compact { r.center().x } else { r.min.x + 9.0 };
                    let icon_rect = Rect::from_center_size(Pos2::new(icon_x, r.center().y), Vec2::splat(if compact { 19.0 } else { 16.0 }));
                    draw_icon(ui.painter(), icon, icon_rect, color);
                    let underline = if compact {
                        Rect::from_center_size(Pos2::new(r.center().x, r.max.y + 5.0), Vec2::new(20.0, 2.0))
                    } else {
                        ui.painter().text(
                            Pos2::new(r.min.x + 24.0, r.center().y),
                            Align2::LEFT_CENTER,
                            label,
                            font.clone(),
                            color,
                        );
                        Rect::from_min_size(Pos2::new(r.min.x + 24.0, r.max.y + 4.0), Vec2::new(wdt - 24.0, 2.0))
                    };
                    if active {
                        ui.painter().rect_filled(underline, CornerRadius::same(1), Color32::WHITE);
                    }
                    let resp = if compact { resp.on_hover_text(label) } else { resp };
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.filter = filter;
                        self.search.clear();
                        self.selected = None;
                        self.hero_idx = 0;
                        self.scroll_to_top = true;
                    }
                    x += wdt + gap;
                }

                // Derecha: buscar, ajustes, vista
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(Rect::from_min_max(
                            Pos2::new(rect.max.x - 600.0, rect.min.y),
                            Pos2::new(rect.max.x - SIDE + 8.0, rect.max.y),
                        ))
                        .layout(Layout::right_to_left(egui::Align::Center)),
                    |ui| {
                        if ui.button(icons::label(icons::GRID, "Cuadrícula")).on_hover_text("Vista clásica").clicked() {
                            self.set_cinema(false);
                        }
                        if ui.button(icons::label(icons::SETTINGS, "Ajustes")).clicked() {
                            self.settings_open = true;
                        }
                        if ui.button(icons::label(icons::ADD, "Añadir juego")).on_hover_text("Un .exe o un juego de emulador").clicked() {
                            self.open_add_form();
                        }
                        ui.add_space(6.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.search)
                                .hint_text(icons::label(icons::SEARCH, "Buscar"))
                                .desired_width(190.0)
                                .margin(egui::Margin::symmetric(12, 7)),
                        );
                    },
                );
            });
    }
}

fn round_base(ui: &mut egui::Ui) -> (Rect, egui::Response) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::click());
    let fill = if resp.hovered() {
        Color32::from_rgba_unmultiplied(80, 82, 92, 230)
    } else {
        Color32::from_rgba_unmultiplied(40, 42, 52, 200)
    };
    ui.painter().circle_filled(rect.center(), 22.0, fill);
    ui.painter().circle_stroke(rect.center(), 21.0, Stroke::new(1.5, Color32::from_white_alpha(200)));
    (rect, resp)
}

fn round_button(ui: &mut egui::Ui, icon: char, hint: &str) -> bool {
    let (rect, resp) = round_base(ui);
    icons::paint(ui.painter(), icon, rect.center(), 24.0, Color32::WHITE, false);
    resp.on_hover_text(hint).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Iconos de Material Symbols para cada sección.
fn draw_icon(painter: &egui::Painter, icon: Icon, r: Rect, color: Color32) {
    let (glyph, filled) = match icon {
        Icon::Home => (icons::HOME, true),
        Icon::Star => (icons::STAR, false),
        Icon::StarFill => (icons::STAR, true),
        Icon::Clock => (icons::HISTORY, false),
        Icon::Steam => (icons::GAMEPAD, false),
        Icon::Epic => (icons::SHIELD, false),
        Icon::Grid => (icons::GRID, false),
        Icon::Custom => (icons::GAME_ASSET, false),
    };
    icons::paint(painter, glyph, r.center(), r.width() * 1.2, color, filled);
}

fn card_interaction(resp: &egui::Response, game: &Game, config: &Config, actions: &mut Vec<Action>) {
    if resp.double_clicked() {
        actions.push(Action::Launch(game.id.clone()));
    } else if resp.clicked() {
        actions.push(Action::Select(game.id.clone()));
    }
    let resp = resp.clone().on_hover_cursor(egui::CursorIcon::PointingHand);
    let id = game.id.clone();
    let has_dir = game.install_dir.is_some();
    let is_fav = config.favorites.contains(&id);
    let is_hidden = config.hidden.contains(&id);
    let has_custom = config.custom_covers.contains_key(&id) || config.custom_banners.contains_key(&id);
    let has_ach = game.achievements.is_some();
    let update = game.update;
    let is_custom_game = game.custom.is_some();
    resp.context_menu(|ui| context_menu(ui, &id, has_dir, is_fav, is_hidden, has_custom, has_ach, update, is_custom_game, actions));
}

/// Tarjeta apaisada. `t` (0..1) es la animación de hover.
fn landscape_card(
    ui: &egui::Ui,
    game: &Game,
    config: &Config,
    attempts: &mut HashMap<String, usize>,
    rect: Rect,
    t: f32,
) {
    let radius = CornerRadius::same(8);
    let painter = ui.painter();

    painter.rect_filled(
        rect.expand(3.0 + 5.0 * t),
        CornerRadius::same(12),
        Color32::from_black_alpha((60.0 + 90.0 * t) as u8),
    );

    let candidates = landscape_candidates(game, config);
    match load_image(ui.ctx(), attempts, &format!("land:{}", game.id), &candidates) {
        Img::Ready(tex) => paint_image_cover(ui, tex, rect, radius),
        state => {
            painter.rect_filled(rect, radius, TILE);
            draw_placeholder_bg(painter, rect, &game.name, radius);
            if t < 0.5 {
                let text = if matches!(state, Img::Loading) { "…".to_string() } else { game.name.clone() };
                let mut job = LayoutJob::single_section(
                    text,
                    TextFormat { font_id: FontId::proportional(20.0), color: Color32::WHITE, ..Default::default() },
                );
                job.wrap = TextWrapping { max_width: rect.width() - 28.0, max_rows: 2, ..Default::default() };
                job.halign = egui::Align::Center;
                let galley = ui.painter().layout_job(job);
                let pos = Pos2::new(rect.center().x, rect.center().y - galley.size().y / 2.0);
                painter.galley(pos, galley, Color32::WHITE);
            }
        }
    }

    if config.favorites.contains(&game.id) {
        let c = Pos2::new(rect.max.x - 16.0, rect.min.y + 16.0);
        painter.circle_filled(c, 11.0, Color32::from_black_alpha(150));
        draw_icon(painter, Icon::StarFill, Rect::from_center_size(c, Vec2::splat(13.0)), FAV_COLOR);
    }

    if let Some(state) = game.update {
        if t < 0.5 {
            update_badge(painter, state, rect.left_bottom() + Vec2::new(8.0, -8.0));
        }
    }

    // Información al pasar el ratón
    if t > 0.0 {
        let a = t.clamp(0.0, 1.0);
        let lower = Rect::from_min_max(Pos2::new(rect.min.x, rect.max.y - rect.height() * 0.6), rect.max);
        gradient(painter, lower, false, Color32::TRANSPARENT, Color32::from_black_alpha((235.0 * a) as u8));

        let galley = one_line(ui, &game.name, 16.0, Color32::WHITE.gamma_multiply(a), rect.width() - 64.0);
        painter.galley(Pos2::new(rect.min.x + 12.0, rect.max.y - 46.0), galley, Color32::WHITE);
        let mut meta = vec![client_name(game.source).to_string()];
        if let Some(s) = game.size_bytes {
            meta.push(format_size(s));
        }
        if let Some(a) = &game.achievements {
            meta.push(format!("{}/{} logros", a.unlocked, a.total()));
        }
        painter.text(
            Pos2::new(rect.min.x + 12.0, rect.max.y - 22.0),
            Align2::LEFT_TOP,
            meta.join(" • "),
            FontId::proportional(12.0),
            SOFT.gamma_multiply(a),
        );

        let c = Pos2::new(rect.max.x - 30.0, rect.max.y - 30.0);
        let (fill, ink) = if game.update.is_some() { (UPDATE_COLOR, Color32::WHITE) } else { (Color32::WHITE, Color32::BLACK) };
        painter.circle_filled(c, 18.0, fill.gamma_multiply(a));
        main_icon(painter, game.update, c, 13.0, ink.gamma_multiply(a));
        painter.rect_stroke(rect, radius, Stroke::new(3.0, Color32::WHITE.gamma_multiply(a)), StrokeKind::Outside);
    }
}

/// Franja oscura con bordes difuminados: opaca junto al borde de la ventana y
/// transparente hacia dentro, con fundido también arriba y abajo.
fn soft_strip(painter: &egui::Painter, rect: Rect, left: bool, alpha: f32) {
    let fade = (rect.height() * 0.14).min(18.0);
    let ys = [rect.min.y, rect.min.y + fade, rect.max.y - fade, rect.max.y];
    let fy = [0.0, 1.0, 1.0, 0.0];
    // Columnas desde el borde exterior hacia dentro
    let w = rect.width();
    let (outer, dir) = if left { (rect.min.x, 1.0) } else { (rect.max.x, -1.0) };
    let xs = [outer, outer + dir * w * 0.45, outer + dir * w * 0.75, outer + dir * w];
    let fx = [1.0, 0.85, 0.4, 0.0];

    let mut mesh = egui::Mesh::default();
    for (y, ay) in ys.iter().zip(fy) {
        for (x, ax) in xs.iter().zip(fx) {
            let a = (alpha * ax * ay * 255.0).round().clamp(0.0, 255.0) as u8;
            mesh.colored_vertex(Pos2::new(*x, *y), Color32::from_black_alpha(a));
        }
    }
    let cols = xs.len() as u32;
    for r in 0..(ys.len() as u32 - 1) {
        for c in 0..(cols - 1) {
            let i = r * cols + c;
            mesh.add_triangle(i, i + 1, i + cols + 1);
            mesh.add_triangle(i, i + cols + 1, i + cols);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Rectángulo con degradado lineal (horizontal: izquierda→derecha; vertical: arriba→abajo).
fn gradient(painter: &egui::Painter, rect: Rect, horizontal: bool, from: Color32, to: Color32) {
    let (tl, tr, br, bl) = if horizontal { (from, to, to, from) } else { (from, from, to, to) };
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), tl);
    mesh.colored_vertex(rect.right_top(), tr);
    mesh.colored_vertex(rect.right_bottom(), br);
    mesh.colored_vertex(rect.left_bottom(), bl);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}
