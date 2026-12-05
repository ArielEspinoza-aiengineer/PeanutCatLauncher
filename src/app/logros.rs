//! Ventana de logros de un juego (común a la vista cine y a la cuadrícula).

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Id, Margin, Pos2, Rect, RichText, Sense, TextureOptions, Vec2,
    load::{SizeHint, TexturePoll},
};

use super::*;
use crate::icons;
use crate::library::Achievement;

const GOLD: Color32 = Color32::from_rgb(236, 178, 84);
const ROW_H: f32 = 72.0;

#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum AchFilter {
    #[default]
    All,
    Unlocked,
    Pending,
}

impl LauncherApp {
    pub(super) fn achievements_window(&mut self, ctx: &egui::Context) {
        let Some(id) = self.achievements_for.clone() else { return };
        let Some(game) = self.game(&id).cloned() else {
            self.achievements_for = None;
            return;
        };
        let Some(data) = game.achievements.clone() else {
            self.achievements_for = None;
            return;
        };

        let screen = ctx.content_rect().size();
        let width = (screen.x - 80.0).clamp(360.0, 720.0);
        let height = (screen.y - 300.0).clamp(160.0, 560.0);
        let mut close = false;

        let modal = egui::Modal::new(Id::unique("logros"))
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .corner_radius(12)
                    .inner_margin(Margin::same(20)),
            )
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icons::TROPHY.to_string()).font(icons::font_fill(26.0)).color(GOLD));
                    ui.label(RichText::new(&game.name).size(22.0).strong().color(TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Cerrar").clicked() {
                            close = true;
                        }
                    });
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!(
                        "{} de {} logros desbloqueados ({:.0} %)",
                        data.unlocked,
                        data.total(),
                        (data.fraction() * 100.0).floor()
                    ))
                    .color(MUTED),
                );
                ui.add(egui::ProgressBar::new(data.fraction()).fill(GOLD).desired_height(8.0));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    for (f, label) in [
                        (AchFilter::All, format!("Todos ({})", data.total())),
                        (AchFilter::Unlocked, format!("Desbloqueados ({})", data.unlocked)),
                        (AchFilter::Pending, format!("Pendientes ({})", data.total() - data.unlocked)),
                    ] {
                        ui.selectable_value(&mut self.ach_filter, f, label);
                    }
                });
                ui.add_space(8.0);

                let rows: Vec<&Achievement> = data
                    .list
                    .iter()
                    .filter(|a| match self.ach_filter {
                        AchFilter::All => true,
                        AchFilter::Unlocked => a.unlocked,
                        AchFilter::Pending => !a.unlocked,
                    })
                    .collect();
                if rows.is_empty() {
                    ui.add_sized(
                        [width, height],
                        egui::Label::new(RichText::new("No hay logros en esta lista.").color(MUTED)),
                    );
                    return;
                }
                // Solo se dibujan (y descargan los iconos de) las filas visibles.
                let filter = self.ach_filter as u8;
                ui.allocate_ui(Vec2::new(width, height), |ui| {
                    ui.set_min_height(height);
                    egui::ScrollArea::vertical()
                        .id_salt(("logros", &game.id, filter))
                        .max_height(height)
                        .min_scrolled_height(height)
                        .auto_shrink(false)
                        .show_rows(ui, ROW_H, rows.len(), |ui, range| {
                            for a in &rows[range] {
                                achievement_row(ui, a);
                            }
                        });
                });
            });

        if close || modal.should_close() {
            self.achievements_for = None;
        }
    }
}

fn achievement_row(ui: &mut egui::Ui, a: &Achievement) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width() - 12.0, ROW_H), Sense::hover());
    let painter = ui.painter_at(rect);
    let fill = if a.unlocked { Color32::from_rgb(40, 40, 50) } else { Color32::from_rgb(28, 30, 39) };
    painter.rect_filled(rect, CornerRadius::same(8), fill);

    let icon_rect = Rect::from_min_size(rect.min + Vec2::new(10.0, 10.0), Vec2::splat(ROW_H - 20.0));
    let uri = if a.unlocked { &a.icon } else { &a.icon_locked };
    let secret = a.hidden && !a.unlocked;
    let texture = uri.as_deref().filter(|_| !secret).and_then(|u| {
        match ui.ctx().try_load_texture(u, TextureOptions::LINEAR, SizeHint::default()) {
            Ok(TexturePoll::Ready { texture }) => Some(texture),
            _ => None,
        }
    });
    match texture {
        Some(tex) => egui::Image::from_texture(tex).corner_radius(6).paint_at(ui, icon_rect),
        None => {
            painter.rect_filled(icon_rect, CornerRadius::same(6), Color32::from_rgb(52, 55, 68));
            let (glyph, color) = if a.unlocked { (icons::TROPHY, GOLD) } else { (icons::LOCK, MUTED) };
            icons::paint(&painter, glyph, icon_rect.center(), 26.0, color, true);
        }
    }

    let x = icon_rect.max.x + 14.0;
    let when = a.unlocked_at.map(relative_time);
    let right_w = if a.unlocked { 120.0 } else { 20.0 };
    let text_w = (rect.max.x - x - right_w).max(80.0);
    let title_color = if a.unlocked { TEXT } else { MUTED };
    let title = one_line(ui, a.title(), 16.0, title_color, text_w);
    painter.galley(Pos2::new(x, rect.min.y + 15.0), title, title_color);
    let detail = one_line(ui, a.detail(), 13.0, MUTED, text_w);
    painter.galley(Pos2::new(x, rect.min.y + 40.0), detail, MUTED);

    if a.unlocked {
        let c = Pos2::new(rect.max.x - 14.0, rect.center().y - 10.0);
        icons::paint(&painter, icons::CHECK, c - Vec2::new(8.0, 0.0), 20.0, GOLD, false);
        if let Some(when) = when {
            painter.text(
                Pos2::new(rect.max.x - 12.0, rect.center().y + 12.0),
                Align2::RIGHT_CENTER,
                when,
                FontId::proportional(12.0),
                MUTED,
            );
        }
    }
    resp.on_hover_text(a.detail());
}
