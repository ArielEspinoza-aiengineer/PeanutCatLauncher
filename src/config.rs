//! Preferencias del usuario guardadas en %APPDATA%\PeanutCatLauncher\config.json

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::library::custom::CustomGame;

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Config {
    pub favorites: HashSet<String>,
    pub hidden: HashSet<String>,
    /// Portadas elegidas a mano: id de juego -> ruta de imagen.
    pub custom_covers: HashMap<String, String>,
    /// Imágenes horizontales elegidas a mano (filas, tarjetas y banner): id de juego -> ruta.
    pub custom_banners: HashMap<String, String>,
    /// Última vez que se lanzó desde este launcher (segundos Unix).
    pub last_launched: HashMap<String, u64>,
    /// `true` = cuadrícula clásica; `false` (por defecto) = vista cine.
    pub grid_view: bool,
    /// Clave opcional de la API de SteamGridDB (la pega el usuario en Ajustes).
    pub steamgriddb_key: Option<String>,
    /// Programas y juegos de emulador añadidos a mano.
    pub custom_games: Vec<CustomGame>,
}

impl Config {
    fn path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("PeanutCatLauncher").join("config.json"))
    }

    /// Ubicación usada antes del cambio de nombre (se lee si aún no hay config nueva).
    fn old_path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("mi-launcher").join("config.json"))
    }

    pub fn load() -> Self {
        Self::path()
            .and_then(|p| fs::read_to_string(p).ok())
            .or_else(|| Self::old_path().and_then(|p| fs::read_to_string(p).ok()))
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = Self::path() else { return };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }
}
