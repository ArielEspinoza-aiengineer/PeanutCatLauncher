//! Detección de actualizaciones pendientes.
//!
//! - Steam: el campo `StateFlags` de cada `appmanifest_*.acf` (mapa de bits).
//! - Epic: no lo guarda en sus manifiestos; el launcher de Epic escribe en su registro
//!   la respuesta `get-installed-apps-response`, que trae `hasUpdate` por juego. Es tan
//!   reciente como la última vez que Epic Games Launcher estuvo abierto.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateState {
    /// Hay una actualización esperando.
    Pending,
    Paused,
    /// El cliente la está descargando o instalando.
    Running,
}

impl UpdateState {
    /// Texto del botón principal (reemplaza a "Jugar").
    pub fn action(self) -> &'static str {
        match self {
            UpdateState::Pending => "Actualizar",
            UpdateState::Paused => "Reanudar",
            UpdateState::Running => "Actualizando",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            UpdateState::Pending => "actualización pendiente",
            UpdateState::Paused => "actualización en pausa",
            UpdateState::Running => "actualizándose",
        }
    }
}

const UPDATE_REQUIRED: u64 = 2;
const UPDATE_RUNNING: u64 = 256;
const UPDATE_PAUSED: u64 = 512;
const UPDATE_STARTED: u64 = 1024;
const DOWNLOADING: u64 = 1_048_576;
const STAGING: u64 = 2_097_152;
const COMMITTING: u64 = 4_194_304;

/// Interpreta el `StateFlags` de Steam.
pub fn from_steam_flags(flags: u64) -> Option<UpdateState> {
    let active = UPDATE_RUNNING | UPDATE_STARTED | DOWNLOADING | STAGING | COMMITTING;
    if flags & (UPDATE_REQUIRED | UPDATE_PAUSED | active) == 0 {
        None
    } else if flags & UPDATE_PAUSED != 0 {
        Some(UpdateState::Paused)
    } else if flags & active != 0 {
        Some(UpdateState::Running)
    } else {
        Some(UpdateState::Pending)
    }
}

#[derive(Debug, Clone)]
pub struct EpicStatus {
    pub installed: bool,
    pub installed_version: String,
    pub update: Option<UpdateState>,
}

/// Estado de los juegos de Epic según el registro más reciente que lo mencione.
pub fn epic_statuses() -> HashMap<String, EpicStatus> {
    let Some(dir) = dirs::data_local_dir().map(|d| d.join("EpicGamesLauncher").join("Saved").join("Logs")) else {
        return HashMap::new();
    };
    let mut logs: Vec<(SystemTime, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("EpicGamesLauncher"))
        .filter(|e| e.path().extension().is_some_and(|x| x == "log"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    logs.sort_by(|a, b| b.0.cmp(&a.0));

    for (_, path) in logs.into_iter().take(4) {
        let Ok(bytes) = fs::read(path) else { continue };
        let found = parse_log(&String::from_utf8_lossy(&bytes));
        if !found.is_empty() {
            return found;
        }
    }
    HashMap::new()
}

/// Última respuesta `get-installed-apps-response` completa del registro.
fn parse_log(text: &str) -> HashMap<String, EpicStatus> {
    for line in text.lines().rev().filter(|l| l.contains("get-installed-apps-response")) {
        let Some(start) = line.find('{') else { continue };
        let Ok(json) = serde_json::from_str::<Value>(line[start..].trim()) else { continue };
        let Some(products) = json["payload"]["products"].as_array() else { continue };
        return products
            .iter()
            .filter_map(|p| {
                let flag = |k: &str| p[k].as_bool().unwrap_or(false);
                let update = if flag("isUpdatePaused") {
                    Some(UpdateState::Paused)
                } else if flag("isUpdating") {
                    Some(UpdateState::Running)
                } else if flag("hasUpdate") {
                    Some(UpdateState::Pending)
                } else {
                    None
                };
                let status = EpicStatus {
                    installed: flag("isInstalled"),
                    installed_version: p["installedVersion"].as_str().unwrap_or_default().to_string(),
                    update,
                };
                Some((p["appName"].as_str()?.to_string(), status))
            })
            .collect();
    }
    HashMap::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_flags() {
        assert_eq!(from_steam_flags(4), None);
        assert_eq!(from_steam_flags(6), Some(UpdateState::Pending));
        assert_eq!(from_steam_flags(518), Some(UpdateState::Paused));
        assert_eq!(from_steam_flags(1026), Some(UpdateState::Running));
    }

    #[test]
    fn epic_log_uses_last_response() {
        let line = |has: bool| {
            format!(
                r#"[x]Log: Sending response: {{"feature":"productinfo","name":"get-installed-apps-response","payload":{{"products":[{{"appName":"Sugar","isInstalled":true,"hasUpdate":{has},"isUpdatePaused":null}}]}}}}"#
            )
        };
        let text = format!("{}\notra línea\n{}\n", line(false), line(true));
        assert_eq!(parse_log(&text)["Sugar"].update, Some(UpdateState::Pending));
    }
}
