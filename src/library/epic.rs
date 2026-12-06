//! Lectura de los manifiestos locales de Epic Games Launcher.

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use serde::Deserialize;

use super::{Game, Source, updates};

#[derive(Deserialize, Default)]
#[serde(default)]
struct Manifest {
    #[serde(rename = "DisplayName")]
    display_name: String,
    #[serde(rename = "AppName")]
    app_name: String,
    #[serde(rename = "MainGameAppName")]
    main_game_app_name: String,
    #[serde(rename = "CatalogNamespace")]
    catalog_namespace: String,
    #[serde(rename = "CatalogItemId")]
    catalog_item_id: String,
    #[serde(rename = "InstallLocation")]
    install_location: String,
    #[serde(rename = "LaunchExecutable")]
    launch_executable: String,
    #[serde(rename = "InstallSize")]
    install_size: u64,
    #[serde(rename = "AppVersionString")]
    version: String,
    #[serde(rename = "bIsIncompleteInstall")]
    incomplete: bool,
    #[serde(rename = "AppCategories")]
    categories: Vec<String>,
}

fn manifests_dir() -> PathBuf {
    let program_data = std::env::var("PROGRAMDATA").unwrap_or_else(|_| r"C:\ProgramData".into());
    PathBuf::from(program_data)
        .join("Epic")
        .join("EpicGamesLauncher")
        .join("Data")
        .join("Manifests")
}

pub fn scan() -> Result<Vec<Game>, String> {
    let dir = manifests_dir();
    let entries = fs::read_dir(&dir).map_err(|_| "no se encontraron manifiestos de Epic Games".to_string())?;

    let mut seen = HashSet::new();
    let mut games = Vec::new();
    let statuses = updates::epic_statuses();

    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("item") {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else { continue };
        let text = String::from_utf8_lossy(&bytes);
        let text = text.trim_start_matches('\u{feff}');
        let Ok(m) = serde_json::from_str::<Manifest>(text) else { continue };

        // Descartamos DLC/contenido adicional e instalaciones a medias.
        let is_addon = (!m.main_game_app_name.is_empty() && m.main_game_app_name != m.app_name)
            || m.categories.iter().any(|c| c.eq_ignore_ascii_case("addons"));
        // Un registro anterior a la versión instalada ya no sirve.
        let update = statuses
            .get(&m.app_name)
            .filter(|s| s.installed && (s.installed_version.is_empty() || s.installed_version == m.version))
            .and_then(|s| s.update);
        if (m.incomplete && update.is_none()) || is_addon || m.launch_executable.is_empty() || m.app_name.is_empty() {
            continue;
        }
        if !seen.insert(m.app_name.clone()) {
            continue;
        }

        let launch_uri = format!(
            "com.epicgames.launcher://apps/{}%3A{}%3A{}?action=launch&silent=true",
            m.catalog_namespace, m.catalog_item_id, m.app_name
        );

        games.push(Game {
            id: format!("epic:{}", m.app_name),
            name: m.display_name.trim().to_string(),
            source: Source::Epic,
            install_dir: (!m.install_location.is_empty()).then(|| PathBuf::from(&m.install_location)),
            covers: Vec::new(),
            landscapes: Vec::new(),
            heroes: Vec::new(),
            logos: Vec::new(),
            // Sin `silent`, para que se vea el cliente actualizando.
            update_uri: launch_uri.replace("&silent=true", ""),
            update,
            custom: None,
            launch_uri,
            store_id: m.catalog_item_id.clone(),
            description: None,
            developer: None,
            achievements: None,
            last_played: None,
            size_bytes: (m.install_size > 0).then_some(m.install_size),
        });
    }
    Ok(games)
}
