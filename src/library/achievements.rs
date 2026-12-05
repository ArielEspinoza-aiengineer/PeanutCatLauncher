//! Logros de Steam leídos de los archivos que el cliente guarda en `appcache/stats`:
//!
//! - `UserGameStatsSchema_<appid>.bin`: definición de los logros (nombre, descripción, icono).
//! - `UserGameStats_<cuenta>_<appid>.bin`: cuáles están desbloqueados y cuándo.
//!
//! Ambos usan el formato KeyValues **binario** de Valve. No necesita clave de API ni internet
//! (solo los iconos se descargan de la CDN de Steam).

use std::cmp::Reverse;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone)]
pub struct Achievement {
    pub name: String,
    pub description: String,
    /// Logro secreto: mientras esté bloqueado no se muestran nombre ni descripción.
    pub hidden: bool,
    pub unlocked: bool,
    /// Momento en que se desbloqueó (segundos Unix).
    pub unlocked_at: Option<u64>,
    pub icon: Option<String>,
    pub icon_locked: Option<String>,
}

impl Achievement {
    pub fn title(&self) -> &str {
        if self.hidden && !self.unlocked { "Logro oculto" } else { &self.name }
    }

    pub fn detail(&self) -> &str {
        if self.hidden && !self.unlocked {
            "Sigue jugando para descubrirlo."
        } else {
            &self.description
        }
    }
}

/// Logros de un juego: primero los desbloqueados (el más reciente arriba), luego los pendientes.
#[derive(Debug, Default)]
pub struct Achievements {
    pub list: Vec<Achievement>,
    pub unlocked: usize,
}

impl Achievements {
    pub fn total(&self) -> usize {
        self.list.len()
    }

    pub fn fraction(&self) -> f32 {
        if self.list.is_empty() { 0.0 } else { self.unlocked as f32 / self.list.len() as f32 }
    }
}

/// Localiza el archivo de estadísticas de usuario más reciente de cada juego.
pub fn user_files(steam_root: &Path) -> HashMap<String, PathBuf> {
    let mut found: HashMap<String, (SystemTime, PathBuf)> = HashMap::new();
    let Ok(read) = fs::read_dir(steam_root.join("appcache").join("stats")) else {
        return HashMap::new();
    };
    for entry in read.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let Some(rest) = name.strip_prefix("UserGameStats_").and_then(|r| r.strip_suffix(".bin")) else {
            continue;
        };
        let Some((_account, app_id)) = rest.split_once('_') else { continue };
        let modified = entry.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
        if found.get(app_id).is_none_or(|(t, _)| modified > *t) {
            found.insert(app_id.to_string(), (modified, entry.path()));
        }
    }
    found.into_iter().map(|(id, (_, path))| (id, path)).collect()
}

/// Logros de un juego, o `None` si no tiene o Steam aún no los ha descargado.
pub fn load(steam_root: &Path, app_id: &str, user_file: Option<&PathBuf>) -> Option<Achievements> {
    let schema_path = steam_root
        .join("appcache")
        .join("stats")
        .join(format!("UserGameStatsSchema_{app_id}.bin"));
    let schema = parse(&fs::read(schema_path).ok()?)?;
    let user = user_file.and_then(|p| fs::read(p).ok()).and_then(|b| parse(&b));
    let result = build(app_id, &schema, user.as_ref());
    (!result.list.is_empty()).then_some(result)
}

fn build(app_id: &str, schema: &Node, user: Option<&Node>) -> Achievements {
    let mut list = Vec::new();
    let stats = schema.get(app_id).and_then(|a| a.get("stats"));
    for (stat_id, stat) in stats.map(Node::entries).unwrap_or_default() {
        // Solo los grupos de logros tienen "bits"; el resto son contadores.
        let Some(bits) = stat.get("bits") else { continue };
        let saved = user.and_then(|u| u.get("cache")).and_then(|c| c.get(stat_id));
        let mask = saved.and_then(|s| s.get("data")).and_then(Node::as_int).unwrap_or(0) as u32;
        let times = saved.and_then(|s| s.get("AchievementTimes"));

        for (bit_id, bit) in bits.entries() {
            let Ok(index) = bit_id.parse::<u32>() else { continue };
            let Some(display) = bit.get("display") else { continue };
            let unlocked = index < 32 && mask & (1 << index) != 0;
            let name = localized(display.get("name"))
                .or_else(|| bit.get("name").and_then(Node::as_str).map(String::from))
                .unwrap_or_default();
            let icon_url = |key: &str| {
                display.get(key).and_then(Node::as_str).filter(|f| !f.is_empty()).map(|file| {
                    format!("https://cdn.cloudflare.steamstatic.com/steamcommunity/public/images/apps/{app_id}/{file}")
                })
            };
            list.push(Achievement {
                name,
                description: localized(display.get("desc")).unwrap_or_default(),
                hidden: display.get("hidden").is_some_and(Node::is_true),
                unlocked,
                unlocked_at: unlocked
                    .then(|| times.and_then(|t| t.get(bit_id)).and_then(Node::as_int))
                    .flatten()
                    .map(|t| u64::from(t as u32))
                    .filter(|&t| t > 0),
                icon: icon_url("icon"),
                icon_locked: icon_url("icon_gray"),
            });
        }
    }
    list.sort_by_key(|a| (!a.unlocked, Reverse(a.unlocked_at), a.hidden));
    let unlocked = list.iter().filter(|a| a.unlocked).count();
    Achievements { list, unlocked }
}

/// Texto en español (latinoamericano primero) o, si no existe, en inglés.
fn localized(node: Option<&Node>) -> Option<String> {
    let node = node?;
    if let Some(text) = node.as_str() {
        return Some(text.to_string());
    }
    ["latam", "spanish", "english"]
        .iter()
        .find_map(|lang| node.get(lang).and_then(Node::as_str).filter(|s| !s.is_empty()))
        .map(String::from)
}

// ------------------------------------------------------------ KeyValues binario

enum Node {
    Obj(Vec<(String, Node)>),
    Str(String),
    Int(i64),
    Other,
}

impl Node {
    fn entries(&self) -> &[(String, Node)] {
        match self {
            Node::Obj(e) => e,
            _ => &[],
        }
    }

    fn get(&self, key: &str) -> Option<&Node> {
        self.entries().iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v)
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Node::Str(s) => Some(s),
            _ => None,
        }
    }

    fn as_int(&self) -> Option<i64> {
        match self {
            Node::Int(i) => Some(*i),
            Node::Str(s) => s.parse().ok(),
            _ => None,
        }
    }

    fn is_true(&self) -> bool {
        self.as_int().is_some_and(|v| v != 0)
    }
}

fn parse(bytes: &[u8]) -> Option<Node> {
    let mut pos = 0;
    parse_object(bytes, &mut pos, 0).map(Node::Obj)
}

fn read_cstr(bytes: &[u8], pos: &mut usize) -> Option<String> {
    let rest = bytes.get(*pos..)?;
    let len = rest.iter().position(|&b| b == 0)?;
    *pos += len + 1;
    Some(String::from_utf8_lossy(&rest[..len]).into_owned())
}

fn read_array<const N: usize>(bytes: &[u8], pos: &mut usize) -> Option<[u8; N]> {
    let out = bytes.get(*pos..*pos + N)?.try_into().ok()?;
    *pos += N;
    Some(out)
}

fn parse_object(bytes: &[u8], pos: &mut usize, depth: u32) -> Option<Vec<(String, Node)>> {
    if depth > 32 {
        return None;
    }
    let mut entries = Vec::new();
    while *pos < bytes.len() {
        let kind = bytes[*pos];
        *pos += 1;
        if kind == 0x08 {
            break;
        }
        let key = read_cstr(bytes, pos)?;
        let value = match kind {
            0x00 => Node::Obj(parse_object(bytes, pos, depth + 1)?),
            0x01 => Node::Str(read_cstr(bytes, pos)?),
            0x02 | 0x04 | 0x06 => Node::Int(i32::from_le_bytes(read_array(bytes, pos)?).into()),
            0x03 => {
                read_array::<4>(bytes, pos)?;
                Node::Other
            }
            0x07 | 0x0A => Node::Int(i64::from_le_bytes(read_array(bytes, pos)?)),
            _ => return None,
        };
        entries.push((key, value));
    }
    Some(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(out: &mut Vec<u8>, key: &str) {
        out.push(0);
        out.extend(key.bytes());
        out.push(0);
    }
    fn text(out: &mut Vec<u8>, key: &str, value: &str) {
        out.push(1);
        out.extend(key.bytes());
        out.push(0);
        out.extend(value.bytes());
        out.push(0);
    }
    fn int(out: &mut Vec<u8>, key: &str, value: i32) {
        out.push(2);
        out.extend(key.bytes());
        out.push(0);
        out.extend(value.to_le_bytes());
    }

    #[test]
    fn reads_unlocked_state() {
        let mut s = Vec::new();
        obj(&mut s, "10");
        obj(&mut s, "stats");
        obj(&mut s, "1");
        obj(&mut s, "bits");
        for (bit, name) in [("0", "Primero"), ("31", "Último")] {
            obj(&mut s, bit);
            obj(&mut s, "display");
            obj(&mut s, "name");
            text(&mut s, "english", "First");
            text(&mut s, "spanish", name);
            s.push(8);
            s.extend([8, 8]);
        }
        s.extend([8, 8, 8, 8, 8]);

        let mut u = Vec::new();
        obj(&mut u, "cache");
        obj(&mut u, "1");
        int(&mut u, "data", i32::MIN); // solo el bit 31
        obj(&mut u, "AchievementTimes");
        int(&mut u, "31", 1_700_000_000);
        u.extend([8, 8, 8, 8]);

        let result = build("10", &parse(&s).unwrap(), Some(&parse(&u).unwrap()));
        assert_eq!((result.unlocked, result.total()), (1, 2));
        assert_eq!(result.list[0].name, "Último");
        assert_eq!(result.list[0].unlocked_at, Some(1_700_000_000));
        assert!(!result.list[1].unlocked);
    }

    #[test]
    fn truncated_file_is_rejected() {
        assert!(parse(&[2, b'a', 0, 1]).is_none());
    }
}
