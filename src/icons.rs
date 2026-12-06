//! Iconos de Google Material Symbols (Rounded), incrustados como fuente.
//! Fuente: https://fonts.google.com/icons — Licencia Apache 2.0 (assets/fonts/LICENSE-MaterialSymbols.txt).
//!
//! Hay dos variantes: contorno (por defecto) y relleno (`fill`).
//! La de contorno también se añade como respaldo de la fuente de texto, así que
//! un icono puede ir dentro de cualquier texto: `icons::label(icons::SEARCH, "Buscar")`.

use eframe::egui::{
    self, Align2, Color32, FontData, FontFamily, FontId, Pos2,
    epaint::text::{FontInsert, FontPriority, FontTweak, InsertFontFamily},
};

// Códigos tomados del archivo oficial de codepoints de Material Symbols Rounded.
pub const HOME: char = '\u{e9b2}';
pub const STAR: char = '\u{f09a}';
pub const HISTORY: char = '\u{e8b3}';
pub const GAMEPAD: char = '\u{ea28}'; // sports_esports
pub const SHIELD: char = '\u{e9e0}';
pub const GRID: char = '\u{e9b0}'; // grid_view
pub const SEARCH: char = '\u{ef7a}';
pub const SETTINGS: char = '\u{e8b8}';
pub const PLAY: char = '\u{e037}'; // play_arrow
pub const ADD: char = '\u{e145}';
pub const CHECK: char = '\u{e668}';
pub const FOLDER: char = '\u{e2c8}'; // folder_open
pub const REFRESH: char = '\u{e5d5}';
pub const MOVIE: char = '\u{e404}';
pub const IMAGE: char = '\u{e3f4}';
pub const VISIBILITY: char = '\u{e8f4}';
pub const VISIBILITY_OFF: char = '\u{e8f5}';
pub const WARNING: char = '\u{f083}';
pub const TROPHY: char = '\u{ea23}';
pub const LOCK: char = '\u{e899}';
pub const EDIT: char = '\u{f097}';
pub const DELETE: char = '\u{e92e}';
pub const GAME_ASSET: char = '\u{e338}'; // videogame_asset
pub const DOWNLOAD: char = '\u{f090}';
pub const PAUSE: char = '\u{e034}';
pub const SYNC: char = '\u{e627}';
pub const CHEVRON_LEFT: char = '\u{e5cb}';
pub const CHEVRON_RIGHT: char = '\u{e5cc}';

const OUTLINE: &str = "material-symbols";
const FILLED: &str = "material-symbols-fill";

pub fn install(ctx: &egui::Context) {
    // Dentro del texto: un poco más grande y bajado para alinearse con las letras.
    let inline = FontTweak { scale: 1.15, y_offset_factor: 0.12, ..Default::default() };
    ctx.add_font(FontInsert::new(
        OUTLINE,
        FontData::from_static(include_bytes!("../assets/fonts/MaterialSymbolsRounded.ttf")).tweak(inline),
        vec![
            InsertFontFamily { family: FontFamily::Proportional, priority: FontPriority::Lowest },
            InsertFontFamily { family: FontFamily::Name(OUTLINE.into()), priority: FontPriority::Highest },
        ],
    ));
    ctx.add_font(FontInsert::new(
        FILLED,
        FontData::from_static(include_bytes!("../assets/fonts/MaterialSymbolsRounded-Fill.ttf")),
        vec![InsertFontFamily { family: FontFamily::Name(FILLED.into()), priority: FontPriority::Highest }],
    ));
}

pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(OUTLINE.into()))
}

pub fn font_fill(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FILLED.into()))
}

/// Icono seguido de texto, para botones y etiquetas.
pub fn label(icon: char, text: &str) -> String {
    format!("{icon}  {text}")
}

/// Dibuja un icono centrado en `center`.
pub fn paint(painter: &egui::Painter, icon: char, center: Pos2, size: f32, color: Color32, filled: bool) {
    let font = if filled { font_fill(size) } else { font(size) };
    painter.text(center, Align2::CENTER_CENTER, icon, font, color);
}
