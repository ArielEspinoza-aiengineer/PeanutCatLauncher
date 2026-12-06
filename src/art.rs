//! Búsqueda de arte (portadas, banners, logos) y descripciones de los juegos.
//!
//! Fuentes, en orden:
//! 1. Catálogo local de Epic Games Launcher (`catcache.bin`): sin red ni claves.
//! 2. API pública de la tienda de Steam (`IStoreBrowseService/GetItems`): sin clave.
//!    Los juegos de Epic que también están en Steam se emparejan por nombre.
//! 3. SteamGridDB (opcional): base de datos comunitaria y gratuita; requiere una clave
//!    que el usuario introduce en Ajustes.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::library::Source;

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct Art {
    pub cover: Option<String>,
    pub landscape: Option<String>,
    pub hero: Option<String>,
    pub logo: Option<String>,
    pub description: Option<String>,
    pub developer: Option<String>,
    /// Ya se intentó con SteamGridDB (para no repetir la consulta).
    pub griddb_tried: bool,
}

impl Art {
    pub fn has_images(&self) -> bool {
        self.cover.is_some() || self.landscape.is_some() || self.hero.is_some()
    }

    /// Completa los campos vacíos con los de `other`.
    fn fill_from(&mut self, other: Art) {
        self.cover = self.cover.take().or(other.cover);
        self.landscape = self.landscape.take().or(other.landscape);
        self.hero = self.hero.take().or(other.hero);
        self.logo = self.logo.take().or(other.logo);
        self.description = self.description.take().or(other.description);
        self.developer = self.developer.take().or(other.developer);
        self.griddb_tried |= other.griddb_tried;
    }
}

/// Resultados guardados en disco para no consultar la red en cada arranque.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ArtCache {
    pub games: HashMap<String, Art>,
}

impl ArtCache {
    fn path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("PeanutCatLauncher").join("art_cache_v2.json"))
    }

    pub fn load() -> Self {
        Self::path()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = Self::path() else { return };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string(self) {
            let _ = fs::write(path, json);
        }
    }
}

/// Lo que el buscador necesita saber de cada juego.
pub struct Request {
    pub id: String,
    pub name: String,
    pub source: Source,
    /// appid de Steam o CatalogItemId de Epic.
    pub store_id: String,
}

pub enum ArtMsg {
    Found(String, Art),
    Done { found: usize, total: usize },
}

/// Lanza la búsqueda en un hilo; los resultados llegan por el canal.
pub fn spawn(requests: Vec<Request>, griddb_key: Option<String>, ctx: eframe::egui::Context) -> Receiver<ArtMsg> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let total = requests.len();
        let mut found = 0;
        resolve_all(requests, griddb_key.as_deref(), |id, art| {
            if art.has_images() {
                found += 1;
            }
            let _ = tx.send(ArtMsg::Found(id, art));
            ctx.request_repaint();
        });
        let _ = tx.send(ArtMsg::Done { found, total });
        ctx.request_repaint();
    });
    rx
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(12)))
        .user_agent("PeanutCatLauncher/0.1")
        .build()
        .into()
}

fn resolve_all(requests: Vec<Request>, griddb_key: Option<&str>, mut emit: impl FnMut(String, Art)) {
    let agent = agent();
    let catalog = epic_catalog();

    // Juegos que buscaremos en Steam: (petición, appid, arte parcial ya encontrado)
    let mut steam: Vec<(Request, u32, Art)> = Vec::new();
    let mut leftover: Vec<(Request, Art)> = Vec::new();

    for req in requests {
        match req.source {
            Source::Steam => match req.store_id.parse() {
                Ok(appid) => steam.push((req, appid, Art::default())),
                Err(_) => leftover.push((req, Art::default())),
            },
            Source::Epic | Source::Custom => {
                let local = catalog.get(&req.store_id).cloned().unwrap_or_default();
                if local.has_images() {
                    emit(req.id, local);
                } else if let Some(appid) = steam_search(&agent, &req.name) {
                    steam.push((req, appid, local));
                } else {
                    leftover.push((req, local));
                }
            }
        }
    }

    let ids: Vec<u32> = steam.iter().map(|(_, id, _)| *id).collect();
    let items = steam_items(&agent, &ids);
    for (req, appid, mut art) in steam {
        if let Some(found) = items.get(&appid) {
            art.fill_from(found.clone());
        }
        if art.has_images() {
            emit(req.id, art);
        } else {
            leftover.push((req, art));
        }
    }

    for (req, mut art) in leftover {
        if let Some(key) = griddb_key {
            if let Some(found) = steamgriddb(&agent, key, &req.name) {
                art.fill_from(found);
            }
            art.griddb_tried = true;
        }
        emit(req.id, art); // aunque esté vacío: queda en caché como "ya buscado"
    }
}

// ------------------------------------------------------------ Epic (local)

/// Lee el catálogo que Epic Games Launcher guarda en disco (JSON en base64).
fn epic_catalog() -> HashMap<String, Art> {
    use base64::Engine;

    let program_data = std::env::var("PROGRAMDATA").unwrap_or_else(|_| r"C:\ProgramData".into());
    let path = PathBuf::from(program_data).join(r"Epic\EpicGamesLauncher\Data\Catalog\catcache.bin");
    let Ok(raw) = fs::read(path) else { return HashMap::new() };
    let raw: Vec<u8> = raw.into_iter().filter(|b| !b.is_ascii_whitespace()).collect();
    let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(raw) else { return HashMap::new() };
    let Ok(Value::Array(items)) = serde_json::from_slice::<Value>(&bytes) else { return HashMap::new() };

    let mut out = HashMap::new();
    for item in items {
        let Some(id) = item["id"].as_str() else { continue };
        let image = |kind: &str| {
            item["keyImages"].as_array()?.iter().find(|k| k["type"] == kind)?["url"].as_str().map(String::from)
        };
        let resized = |url: Option<String>, w: u32, h: u32| {
            url.map(|u| format!("{u}?resize=1&w={w}&h={h}&quality=medium"))
        };
        let tall = image("DieselGameBoxTall");
        let wide = image("DieselGameBox");
        let art = Art {
            cover: resized(tall, 600, 800),
            landscape: resized(wide.clone(), 960, 540),
            hero: resized(wide, 1920, 1080),
            logo: image("DieselGameBoxLogo"),
            description: item["description"]
                .as_str()
                .map(clean_text)
                .filter(|d| !d.is_empty() && normalize(d) != normalize(item["title"].as_str().unwrap_or(""))),
            developer: item["developer"].as_str().map(String::from).filter(|s| !s.is_empty()),
            griddb_tried: false,
        };
        out.insert(id.to_string(), art);
    }
    out
}

// ------------------------------------------------------------ Steam (API pública)

const STEAM_ASSETS: &str = "https://shared.akamai.steamstatic.com/store_item_assets/";

fn steam_items(agent: &ureq::Agent, appids: &[u32]) -> HashMap<u32, Art> {
    let mut out = HashMap::new();
    for chunk in appids.chunks(40) {
        let ids: Vec<Value> = chunk.iter().map(|id| serde_json::json!({ "appid": id })).collect();
        let input = serde_json::json!({
            "ids": ids,
            "context": { "language": "spanish", "country_code": "US" },
            "data_request": { "include_assets": true, "include_basic_info": true }
        });
        let body = agent
            .get("https://api.steampowered.com/IStoreBrowseService/GetItems/v1/")
            .query("input_json", input.to_string())
            .call()
            .and_then(|mut r| r.body_mut().read_to_string());
        let Ok(body) = body else { continue };
        let Ok(json) = serde_json::from_str::<Value>(&body) else { continue };
        let Some(items) = json["response"]["store_items"].as_array() else { continue };

        for item in items {
            let Some(appid) = item["appid"].as_u64() else { continue };
            let assets = &item["assets"];
            let Some(format) = assets["asset_url_format"].as_str() else { continue };
            let url = |key: &str| {
                assets[key].as_str().map(|file| format!("{STEAM_ASSETS}{}", format.replace("${FILENAME}", file)))
            };
            let info = &item["basic_info"];
            out.insert(
                appid as u32,
                Art {
                    cover: url("library_capsule").or_else(|| url("library_capsule_2x")),
                    landscape: url("header").or_else(|| url("header_2x")),
                    hero: url("library_hero").or_else(|| url("page_background")),
                    logo: url("library_logo"),
                    description: info["short_description"].as_str().map(clean_text).filter(|s| !s.is_empty()),
                    developer: info["developers"][0]["name"].as_str().map(String::from),
                    griddb_tried: false,
                },
            );
        }
    }
    out
}

/// Busca un juego en la tienda de Steam por nombre exacto (ignorando ®, ™ y signos).
fn steam_search(agent: &ureq::Agent, name: &str) -> Option<u32> {
    let body = agent
        .get("https://store.steampowered.com/api/storesearch/")
        .query("term", name)
        .query("l", "spanish")
        .query("cc", "US")
        .call()
        .ok()?
        .body_mut()
        .read_to_string()
        .ok()?;
    let json: Value = serde_json::from_str(&body).ok()?;
    let target = normalize(name);
    json["items"]
        .as_array()?
        .iter()
        .find(|it| it["name"].as_str().is_some_and(|n| normalize(n) == target))
        .and_then(|it| it["id"].as_u64())
        .map(|id| id as u32)
}

// ------------------------------------------------------------ SteamGridDB (opcional)

fn steamgriddb(agent: &ureq::Agent, key: &str, name: &str) -> Option<Art> {
    let get = |path: &str| -> Option<Value> {
        let body = agent
            .get(format!("https://www.steamgriddb.com/api/v2/{path}"))
            .header("Authorization", format!("Bearer {key}"))
            .call()
            .ok()?
            .body_mut()
            .read_to_string()
            .ok()?;
        let json: Value = serde_json::from_str(&body).ok()?;
        json["success"].as_bool().filter(|&ok| ok)?;
        Some(json)
    };
    let first_url = |json: Option<Value>| json?["data"][0]["url"].as_str().map(String::from);

    let search = get(&format!("search/autocomplete/{}", percent_encode(name)))?;
    let target = normalize(name);
    let results = search["data"].as_array()?;
    let game = results
        .iter()
        .find(|g| g["name"].as_str().is_some_and(|n| normalize(n) == target))
        .or_else(|| results.first())?;
    let id = game["id"].as_u64()?;

    let art = Art {
        cover: first_url(get(&format!("grids/game/{id}?dimensions=600x900"))),
        landscape: first_url(get(&format!("grids/game/{id}?dimensions=920x430,460x215"))),
        hero: first_url(get(&format!("heroes/game/{id}"))),
        logo: first_url(get(&format!("logos/game/{id}"))),
        ..Default::default()
    };
    art.has_images().then_some(art)
}

// ------------------------------------------------------------ utilidades

fn normalize(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn percent_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Quita etiquetas HTML sencillas y entidades comunes de las descripciones.
fn clean_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
        .replace("&nbsp;", " ")
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_names() {
        assert_eq!(normalize("Rocket League®"), normalize("ROCKET LEAGUE"));
        assert_eq!(normalize("Hollow Knight: Silksong"), "hollow knight silksong");
        assert_eq!(percent_encode("Rocket League®"), "Rocket%20League%C2%AE");
        assert_eq!(clean_text("<b>Hola</b> &amp; adiós"), "Hola & adiós");
    }
}
