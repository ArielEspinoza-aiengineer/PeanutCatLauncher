//! Lectura de la biblioteca local de Steam.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::{achievements, updates, vdf};
use super::{Game, Source};

/// Apps que no son juegos (runtimes, redistribuibles, Proton…).
const IGNORED_APP_IDS: &[&str] = &[
    "228980",  // Steamworks Common Redistributables
    "1070560", // Steam Linux Runtime
    "1391110", // Steam Linux Runtime - Soldier
    "1628350", // Steam Linux Runtime - Sniper
    "1493710", // Proton Experimental
    "1826330", // Proton EasyAntiCheat Runtime
    "1161040", // Proton BattlEye Runtime
    "2180100", // Proton Hotfix
];

fn is_ignored(app_id: &str, name: &str) -> bool {
    let lower = name.to_lowercase();
    IGNORED_APP_IDS.contains(&app_id)
        || lower.starts_with("proton ")
        || lower.starts_with("steam linux runtime")
        || lower.contains("redistributable")
}

/// Ruta de instalación de Steam (registro de Windows con valor por defecto como respaldo).
pub fn steam_root() -> Option<PathBuf> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    let candidates = [
        (HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Valve\Steam", "InstallPath"),
    ];
    for (hive, path, value) in candidates {
        if let Ok(key) = RegKey::predef(hive).open_subkey(path) {
            if let Ok(dir) = key.get_value::<String, _>(value) {
                let dir = PathBuf::from(dir);
                if dir.join("steamapps").is_dir() {
                    return Some(dir);
                }
            }
        }
    }
    let fallback = PathBuf::from(r"C:\Program Files (x86)\Steam");
    fallback.join("steamapps").is_dir().then_some(fallback)
}

/// Todas las carpetas de biblioteca (incluida la principal).
fn library_folders(root: &Path) -> Vec<PathBuf> {
    let mut folders = vec![root.to_path_buf()];
    let vdf_path = root.join("steamapps").join("libraryfolders.vdf");
    if let Ok(text) = fs::read_to_string(&vdf_path) {
        let doc = vdf::parse(&text);
        if let Some(libs) = doc.get("libraryfolders") {
            for (_, lib) in libs.entries() {
                // Formato nuevo: { "path" "..." } — formato antiguo: "1" "D:\\Steam"
                let path = lib.get_str("path").or_else(|| lib.as_str());
                if let Some(p) = path {
                    let p = PathBuf::from(p);
                    if p.join("steamapps").is_dir() && !folders.iter().any(|f| same_path(f, &p)) {
                        folders.push(p);
                    }
                }
            }
        }
    }
    folders
}

fn same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase();
    norm(a) == norm(b)
}

/// Imágenes que el cliente de Steam ya tiene descargadas para una app.
#[derive(Default)]
struct LocalArt {
    files: Vec<(String, PathBuf)>, // (nombre de archivo, ruta)
}

impl LocalArt {
    fn find(root: &Path, app_id: &str) -> Self {
        let cache = root.join("appcache").join("librarycache");
        let mut files = Vec::new();

        // Formato antiguo: librarycache/<appid>_<nombre>.jpg
        for name in ["library_600x900.jpg", "library_hero.jpg", "header.jpg", "logo.png"] {
            let old = cache.join(format!("{app_id}_{name}"));
            if old.is_file() {
                files.push((name.to_string(), old));
            }
        }

        // Formato nuevo: librarycache/<appid>/[<hash>/]<nombre>
        let mut stack = vec![(cache.join(app_id), 0u8)];
        while let Some((dir, depth)) = stack.pop() {
            let Ok(read) = fs::read_dir(&dir) else { continue };
            for entry in read.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if depth < 2 {
                        stack.push((path, depth + 1));
                    }
                } else if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    files.push((name.to_string(), path));
                }
            }
        }
        Self { files }
    }

    /// URIs de los archivos cuyos nombres aparecen en `names`, en ese orden de preferencia.
    fn uris(&self, names: &[&str]) -> Vec<String> {
        names
            .iter()
            .flat_map(|n| self.files.iter().filter(move |(f, _)| f == n))
            .map(|(_, p)| format!("file://{}", p.to_string_lossy().replace('\\', "/")))
            .collect()
    }
}

const CDN: &str = "https://cdn.cloudflare.steamstatic.com/steam/apps";
const CDN2: &str = "https://shared.steamstatic.com/store_item_assets/steam/apps";

pub fn scan() -> Result<Vec<Game>, String> {
    let root = steam_root().ok_or("no se encontró la instalación de Steam")?;
    let mut seen = HashSet::new();
    let mut games = Vec::new();
    let stats_files = achievements::user_files(&root);

    for lib in library_folders(&root) {
        let steamapps = lib.join("steamapps");
        let Ok(entries) = fs::read_dir(&steamapps) else { continue };
        for entry in entries.flatten() {
            let file_name = entry.file_name().to_string_lossy().to_string();
            if !(file_name.starts_with("appmanifest_") && file_name.ends_with(".acf")) {
                continue;
            }
            let Ok(text) = fs::read_to_string(entry.path()) else { continue };
            let doc = vdf::parse(&text);
            let Some(app) = doc.get("AppState") else { continue };
            let (Some(app_id), Some(name)) = (app.get_str("appid"), app.get_str("name")) else {
                continue;
            };
            if is_ignored(app_id, name) || !seen.insert(app_id.to_string()) {
                continue;
            }

            let install_dir = app
                .get_str("installdir")
                .map(|d| steamapps.join("common").join(d));
            let last_played = app
                .get_str("LastPlayed")
                .and_then(|s| s.parse::<u64>().ok())
                .filter(|&t| t > 0);
            let size_bytes = app.get_str("SizeOnDisk").and_then(|s| s.parse().ok());

            let art = LocalArt::find(&root, app_id);

            let mut covers = art.uris(&["library_600x900_2x.jpg", "library_600x900.jpg", "library_capsule.jpg"]);
            covers.push(format!("{CDN}/{app_id}/library_600x900.jpg"));
            covers.push(format!("{CDN2}/{app_id}/library_600x900.jpg"));
            covers.extend(art.uris(&["header.jpg", "library_header.jpg"]));
            covers.push(format!("{CDN}/{app_id}/header.jpg"));

            let mut landscapes = art.uris(&["header.jpg", "library_header.jpg"]);
            landscapes.push(format!("{CDN}/{app_id}/header.jpg"));
            landscapes.push(format!("{CDN2}/{app_id}/header.jpg"));

            let mut heroes = art.uris(&["library_hero.jpg"]);
            heroes.push(format!("{CDN}/{app_id}/library_hero.jpg"));
            heroes.push(format!("{CDN2}/{app_id}/library_hero.jpg"));

            let mut logos = art.uris(&["logo.png"]);
            logos.push(format!("{CDN}/{app_id}/logo.png"));

            games.push(Game {
                id: format!("steam:{app_id}"),
                name: name.trim().to_string(),
                source: Source::Steam,
                install_dir,
                covers,
                landscapes,
                heroes,
                logos,
                launch_uri: format!("steam://rungameid/{app_id}"),
                update: app
                    .get_str("StateFlags")
                    .and_then(|f| f.parse().ok())
                    .and_then(updates::from_steam_flags),
                // Steam no ofrece una URI para actualizar un solo juego: se abren las descargas.
                update_uri: "steam://nav/downloads".to_string(),
                custom: None,
                store_id: app_id.to_string(),
                description: None,
                developer: None,
                achievements: achievements::load(&root, app_id, stats_files.get(app_id)).map(Arc::new),
                last_played,
                size_bytes,
            });
        }
    }
    Ok(games)
}
