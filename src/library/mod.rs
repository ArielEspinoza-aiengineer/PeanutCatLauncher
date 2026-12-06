pub mod achievements;
pub mod custom;
pub mod epic;
pub mod steam;
pub mod updates;
pub mod vdf;

use std::path::PathBuf;
use std::sync::Arc;

#[allow(unused_imports)] // `Achievement` no lo usan todos los binarios
pub use achievements::{Achievement, Achievements};
pub use updates::UpdateState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Steam,
    Epic,
    /// Programas y emuladores añadidos a mano.
    Custom,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::Steam => "STEAM",
            Source::Epic => "EPIC",
            Source::Custom => "LOCAL",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Game {
    /// Identificador único y estable, p. ej. `steam:440` o `epic:Sugar`.
    pub id: String,
    pub name: String,
    pub source: Source,
    pub install_dir: Option<PathBuf>,
    /// URIs de portada a probar en orden (`file://…` o `https://…`).
    pub covers: Vec<String>,
    /// Imágenes apaisadas (cabecera de tienda) para las filas de la vista cine.
    pub landscapes: Vec<String>,
    /// Imágenes de fondo grandes para el banner principal.
    pub heroes: Vec<String>,
    /// Logo del juego con fondo transparente.
    pub logos: Vec<String>,
    /// URI que abre el cliente correspondiente y lanza el juego.
    pub launch_uri: String,
    /// appid de Steam o CatalogItemId de Epic (para buscar arte).
    pub store_id: String,
    pub description: Option<String>,
    pub developer: Option<String>,
    /// Logros (solo Steam); compartidos para que clonar un juego sea barato.
    pub achievements: Option<Arc<Achievements>>,
    /// Actualización pendiente, si el cliente la ha marcado.
    pub update: Option<UpdateState>,
    /// URI que abre el cliente para actualizar.
    pub update_uri: String,
    /// Programa o emulador añadido a mano (se inicia directamente, sin cliente).
    pub custom: Option<Arc<custom::CustomGame>>,
    /// Última vez jugado según el cliente (segundos Unix).
    pub last_played: Option<u64>,
    pub size_bytes: Option<u64>,
}

#[derive(Default)]
pub struct ScanResult {
    pub games: Vec<Game>,
    pub warnings: Vec<String>,
}

/// Escanea Steam y Epic y devuelve todos los juegos instalados.
pub fn scan_all() -> ScanResult {
    let mut result = ScanResult::default();

    match steam::scan() {
        Ok(games) => result.games.extend(games),
        Err(e) => result.warnings.push(format!("Steam: {e}")),
    }
    match epic::scan() {
        Ok(games) => result.games.extend(games),
        Err(e) => result.warnings.push(format!("Epic: {e}")),
    }

    result
        .games
        .sort_by_key(|g| g.name.to_lowercase());
    result
}
