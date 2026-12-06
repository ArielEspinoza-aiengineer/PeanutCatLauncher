//! Formulario «Añadir / Editar juego» y confirmación para quitar juegos propios.

use eframe::egui::{self, Color32, Id, Margin, RichText, Vec2};

use super::*;
use crate::icons;
use crate::library::custom::{CustomGame, FormMode, GameForm, preset_for};

enum FormOutcome {
    Keep,
    Cancel,
    Submit,
}

impl LauncherApp {
    pub(super) fn open_add_form(&mut self) {
        self.form = Some(GameForm::default());
    }

    pub(super) fn open_edit_form(&mut self, id: &str) {
        if let Some(game) = self.config.custom_games.iter().find(|g| g.id == id) {
            let mut form = GameForm::from_game(game);
            let to_path = |uri: &String| uri.strip_prefix("file://").unwrap_or(uri).replace('/', "\\");
            form.cover = self.config.custom_covers.get(id).map(to_path).unwrap_or_default();
            form.banner = self.config.custom_banners.get(id).map(to_path).unwrap_or_default();
            self.form = Some(form);
        }
    }

    pub(super) fn form_window(&mut self, ctx: &egui::Context) {
        let Some(mut form) = self.form.take() else { return };
        let mut outcome = FormOutcome::Keep;
        let editing = form.editing.is_some();

        let modal = egui::Modal::new(Id::unique("form_juego"))
            .frame(egui::Frame::new().fill(PANEL).corner_radius(12).inner_margin(Margin::same(22)))
            .show(ctx, |ui| {
                ui.set_width(560.0);
                ui.label(
                    RichText::new(if editing { "Editar juego" } else { "Añadir juego" })
                        .size(22.0)
                        .strong()
                        .color(TEXT),
                );
                ui.add_space(8.0);

                if !editing {
                    ui.horizontal(|ui| {
                        for (mode, label) in [
                            (FormMode::Program, "Programa"),
                            (FormMode::Rom, "Juego de emulador"),
                            (FormMode::Folder, "Carpeta de juegos"),
                        ] {
                            ui.selectable_value(&mut form.mode, mode, label);
                        }
                    });
                    let hint = match form.mode {
                        FormMode::Program => "Un .exe, acceso directo (.lnk) o archivo .bat de cualquier lugar.",
                        FormMode::Rom => "Un juego (ROM o imagen de disco) que se abre con su emulador.",
                        FormMode::Folder => "Añade de una vez todos los juegos de una carpeta con el mismo emulador.",
                    };
                    ui.label(RichText::new(hint).color(MUTED).size(13.0));
                    ui.add_space(8.0);
                }

                let exe_label = if form.mode == FormMode::Program { "Programa" } else { "Emulador" };
                if path_row(ui, "f_exe", exe_label, &mut form.exe, || {
                    rfd::FileDialog::new()
                        .set_title(exe_label)
                        .add_filter("Programas", &["exe", "lnk", "bat", "cmd", "url"])
                        .add_filter("Todos los archivos", &["*"])
                        .pick_file()
                }) {
                    form.apply_preset();
                }
                if form.mode != FormMode::Program {
                    if let Some(p) = preset_for(&form.exe) {
                        ui.label(RichText::new(format!("Plantilla de {} aplicada; puedes cambiarla abajo.", p.emulator)).color(MUTED).size(12.5));
                    }
                }

                match form.mode {
                    FormMode::Rom => {
                        path_row(ui, "f_rom", "Juego", &mut form.rom, || {
                            rfd::FileDialog::new().set_title("Juego (ROM o imagen de disco)").pick_file()
                        });
                    }
                    FormMode::Folder => {
                        path_row(ui, "f_folder", "Carpeta", &mut form.folder, || {
                            rfd::FileDialog::new().set_title("Carpeta con los juegos").pick_folder()
                        });
                        field_row(ui, "f_exts", "Extensiones", &mut form.extensions, "iso, cue, z64…");
                    }
                    FormMode::Program => {}
                }

                if form.mode != FormMode::Folder {
                    let hint = match form.mode {
                        FormMode::Program => "Se usa el nombre del archivo",
                        _ => "Se usa el nombre de la ROM",
                    };
                    field_row(ui, "f_name", "Nombre", &mut form.name, hint);
                }
                let args_hint = if form.mode == FormMode::Program { "Opcional" } else { "{rom} = ruta del juego" };
                field_row(ui, "f_args", "Argumentos", &mut form.args, args_hint);

                if form.mode != FormMode::Folder {
                    ui.add_space(4.0);
                    path_row(ui, "f_cover", "Vertical", &mut form.cover, || {
                        rfd::FileDialog::new()
                            .set_title("Portada vertical")
                            .add_filter("Imágenes", &["jpg", "jpeg", "png", "webp", "gif", "bmp"])
                            .pick_file()
                    });
                    path_row(ui, "f_banner", "Horizontal", &mut form.banner, || {
                        rfd::FileDialog::new()
                            .set_title("Imagen horizontal")
                            .add_filter("Imágenes", &["jpg", "jpeg", "png", "webp", "gif", "bmp"])
                            .pick_file()
                    });
                    ui.label(
                        RichText::new("Imágenes opcionales. La vertical se ve en la vista Cuadrícula; la horizontal, en las filas y el banner de la vista Cine. Sin imágenes se buscan solas (SteamGridDB, si pusiste tu clave).")
                            .color(MUTED)
                            .size(12.5),
                    );
                }

                if let Some(error) = &form.error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(format!("{} {error}", icons::WARNING)).color(Color32::from_rgb(255, 120, 110)));
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let add = egui::Button::new(RichText::new(if editing { "Guardar" } else { "Añadir" }).strong().color(Color32::BLACK))
                        .fill(Color32::WHITE)
                        .min_size(Vec2::new(110.0, 34.0));
                    if ui.add(add).clicked() {
                        outcome = FormOutcome::Submit;
                    }
                    if ui.add(egui::Button::new("Cancelar").min_size(Vec2::new(90.0, 34.0))).clicked() {
                        outcome = FormOutcome::Cancel;
                    }
                });
            });

        if modal.should_close() {
            outcome = FormOutcome::Cancel;
        }
        match outcome {
            FormOutcome::Keep => self.form = Some(form),
            FormOutcome::Cancel => {}
            FormOutcome::Submit => match form.build(&self.config.custom_games) {
                Ok(games) => self.save_custom(ctx, games, &form.cover, &form.banner),
                Err(error) => {
                    form.error = Some(error);
                    self.form = Some(form);
                }
            },
        }
    }

    fn save_custom(&mut self, ctx: &egui::Context, games: Vec<CustomGame>, cover: &str, banner: &str) {
        let first = games.first().map(|g| g.id.clone());
        let count = games.len();
        for game in &games {
            match self.config.custom_games.iter().position(|g| g.id == game.id) {
                Some(pos) => self.config.custom_games[pos] = game.clone(),
                None => self.config.custom_games.push(game.clone()),
            }
        }
        if let (1, Some(id)) = (count, &first) {
            let uri = |path: &str| format!("file://{}", path.trim().trim_matches('"').replace('\\', "/"));
            if !cover.trim().is_empty() {
                self.config.custom_covers.insert(id.clone(), uri(cover));
            }
            if !banner.trim().is_empty() {
                self.config.custom_banners.insert(id.clone(), uri(banner));
            }
            self.forget_cover_attempts(id);
        }
        self.config.save();
        self.rescan();
        self.selected = first;
        self.scroll_to_top = true;
        self.set_status(if count == 1 {
            format!("«{}» añadido a tu biblioteca", games[0].name)
        } else {
            format!("{count} juegos añadidos a tu biblioteca")
        });
        self.start_art_search(ctx, false);
    }

    /// Quita un juego propio de la biblioteca (no borra nada del disco).
    pub(super) fn remove_custom(&mut self, id: &str) {
        self.config.custom_games.retain(|g| g.id != id);
        self.config.favorites.remove(id);
        self.config.hidden.remove(id);
        self.config.custom_covers.remove(id);
        self.config.custom_banners.remove(id);
        self.config.last_launched.remove(id);
        self.config.save();
        if self.selected.as_deref() == Some(id) {
            self.selected = None;
        }
        self.rescan();
    }

    pub(super) fn confirm_remove_window(&mut self, ctx: &egui::Context) {
        let Some(id) = self.confirm_remove.clone() else { return };
        let name = self.game(&id).map(|g| g.name.clone()).unwrap_or_default();
        let mut remove = false;
        let mut cancel = false;
        let modal = egui::Modal::new(Id::unique("quitar_juego"))
            .frame(egui::Frame::new().fill(PANEL).corner_radius(12).inner_margin(Margin::same(22)))
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.label(RichText::new(format!("¿Quitar «{name}» de la biblioteca?")).size(19.0).strong().color(TEXT));
                ui.add_space(6.0);
                ui.label(RichText::new("Solo se quita de PeanutCatLauncher. No se borra nada de tu PC.").color(MUTED));
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(RichText::new("Quitar").strong()).min_size(Vec2::new(100.0, 32.0))).clicked() {
                        remove = true;
                    }
                    if ui.add(egui::Button::new("Cancelar").min_size(Vec2::new(90.0, 32.0))).clicked() {
                        cancel = true;
                    }
                });
            });
        if remove {
            self.confirm_remove = None;
            self.remove_custom(&id);
            self.set_status(format!("«{name}» quitado de la biblioteca"));
        } else if cancel || modal.should_close() {
            self.confirm_remove = None;
        }
    }
}

/// Fila «etiqueta + campo de texto».
fn field_row(ui: &mut egui::Ui, salt: &str, label: &str, value: &mut String, hint: &str) {
    ui.horizontal(|ui| {
        ui.add_sized([100.0, 28.0], egui::Label::new(RichText::new(label).color(SOFT_TEXT)));
        ui.add(
            egui::TextEdit::singleline(value)
                .id_salt(salt)
                .hint_text(hint)
                .desired_width(420.0)
                .margin(Margin::symmetric(8, 5)),
        );
    });
}

/// Fila con campo de texto y botón «Examinar…». Devuelve `true` si se eligió un archivo.
fn path_row(
    ui: &mut egui::Ui,
    salt: &str,
    label: &str,
    value: &mut String,
    browse: impl FnOnce() -> Option<std::path::PathBuf>,
) -> bool {
    let mut picked = false;
    ui.horizontal(|ui| {
        ui.add_sized([100.0, 28.0], egui::Label::new(RichText::new(label).color(SOFT_TEXT)));
        ui.add(
            egui::TextEdit::singleline(value)
                .id_salt(salt)
                .desired_width(330.0)
                .margin(Margin::symmetric(8, 5)),
        );
        if ui.button(icons::label(icons::FOLDER, "Examinar…")).clicked() {
            if let Some(path) = browse() {
                *value = path.to_string_lossy().to_string();
                picked = true;
            }
        }
    });
    picked
}

const SOFT_TEXT: Color32 = Color32::from_rgb(200, 202, 210);
