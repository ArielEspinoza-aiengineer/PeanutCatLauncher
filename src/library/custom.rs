//! Juegos añadidos a mano: programas (.exe, accesos directos, .bat…) y juegos de emuladores.
//!
//! Se guardan en `config.json` y se muestran junto a los de Steam y Epic. Un juego de
//! emulador es el ejecutable del emulador más la ROM; los argumentos son una plantilla
//! donde `{rom}` se sustituye por la ruta de la ROM.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::{Game, Source};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CustomGame {
    pub id: String,
    pub name: String,
    /// Programa a ejecutar (el juego, o el emulador).
    pub exe: String,
    /// Argumentos; puede contener `{rom}`.
    #[serde(default)]
    pub args: String,
    /// ROM o imagen de disco, si es un juego de emulador.
    #[serde(default)]
    pub rom: Option<String>,
    /// Carpeta de trabajo; por defecto, la del programa.
    #[serde(default)]
    pub work_dir: Option<String>,
}

impl CustomGame {
    /// Argumentos ya separados y con `{rom}` sustituida. Si hay ROM y la plantilla no la
    /// menciona, se añade al final.
    pub fn command_args(&self) -> Vec<String> {
        let mut args = split_args(&self.args);
        if let Some(rom) = &self.rom {
            let mut used = false;
            for a in &mut args {
                if a.contains("{rom}") {
                    *a = a.replace("{rom}", rom);
                    used = true;
                }
            }
            if !used {
                args.push(rom.clone());
            }
        }
        args
    }

    fn folder(&self) -> Option<PathBuf> {
        Path::new(&self.exe).parent().map(Path::to_path_buf)
    }

    /// Inicia el juego sin esperar a que termine.
    pub fn launch(&self) -> Result<(), String> {
        let exe = Path::new(&self.exe);
        if !exe.exists() {
            return Err(format!("no se encontró el programa «{}»", self.exe));
        }
        if let Some(rom) = &self.rom {
            if !Path::new(rom).exists() {
                return Err(format!("no se encontró el juego «{rom}»"));
            }
        }
        let ext = exe.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if matches!(ext.as_str(), "lnk" | "url") {
            return open::that(exe).map_err(|e| e.to_string());
        }
        let mut cmd = Command::new(exe);
        cmd.args(self.command_args());
        let cwd = self.work_dir.as_deref().map(PathBuf::from).or_else(|| self.folder());
        if let Some(dir) = cwd.filter(|d| d.is_dir()) {
            cmd.current_dir(dir);
        }
        match cmd.spawn() {
            Ok(_) => Ok(()),
            // 740: el programa pide permisos de administrador; ShellExecute muestra el aviso de Windows.
            Err(e) if e.raw_os_error() == Some(740) => open::that(exe).map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn to_game(&self) -> Game {
        let folder = self.folder();
        let mut description = None;
        if self.rom.is_some() {
            let emu = Path::new(&self.exe).file_stem().and_then(|s| s.to_str()).unwrap_or("emulador");
            description = Some(format!("Juego de emulador, se abre con {emu}."));
        }
        Game {
            id: self.id.clone(),
            name: self.name.clone(),
            source: Source::Custom,
            install_dir: folder.filter(|d| d.is_dir()),
            covers: Vec::new(),
            landscapes: Vec::new(),
            heroes: Vec::new(),
            logos: Vec::new(),
            launch_uri: String::new(),
            store_id: String::new(),
            description,
            developer: None,
            achievements: None,
            update: None,
            update_uri: String::new(),
            custom: Some(Arc::new(self.clone())),
            last_played: None,
            size_bytes: None,
        }
    }
}

/// Comprueba que una imagen de portada se puede leer. El formato se detecta por el contenido,
/// no por la extensión (un `.jpg` puede ser en realidad AVIF o WebP).
pub fn check_image(path: &str) -> Result<(), String> {
    let path = path.trim().trim_matches('"');
    let mut head = [0u8; 12];
    let mut file = fs::File::open(path).map_err(|_| "No encontré esa imagen.".to_string())?;
    std::io::Read::read(&mut file, &mut head).map_err(|e| e.to_string())?;
    if &head[4..8] == b"ftyp" && matches!(&head[8..12], b"avif" | b"avis") {
        return Err("Esa imagen es AVIF (aunque se llame .jpg), un formato que el launcher aún no puede leer. Guárdala como JPG, PNG o WebP.".into());
    }
    if &head[4..8] == b"ftyp" && matches!(&head[8..12], b"heic" | b"heix" | b"mif1" | b"msf1") {
        return Err("Esa imagen es HEIC, un formato que el launcher no puede leer. Guárdala como JPG o PNG.".into());
    }
    image::ImageReader::open(path)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| e.to_string())?
        .decode()
        .map(|_| ())
        .map_err(|e| format!("No se pudo leer la imagen: {e}"))
}

/// Id estable: el mismo programa (y ROM) siempre da el mismo id.
pub fn make_id(exe: &str, rom: Option<&str>) -> String {
    let text = format!("{}|{}", exe.to_lowercase(), rom.unwrap_or("").to_lowercase());
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("custom:{hash:016x}")
}

/// Separa argumentos como lo haría una consola: espacios y comillas dobles.
pub fn split_args(text: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut has_token = false;
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                has_token = true;
            }
            c if c.is_whitespace() && !quoted => {
                if has_token {
                    args.push(std::mem::take(&mut current));
                    has_token = false;
                }
            }
            c => {
                current.push(c);
                has_token = true;
            }
        }
    }
    if has_token {
        args.push(current);
    }
    args
}

/// Plantilla de argumentos y extensiones de ROM para emuladores conocidos, según el
/// nombre del ejecutable. Son un punto de partida: se pueden editar.
pub struct Preset {
    pub emulator: &'static str,
    pub args: &'static str,
    pub extensions: &'static str,
}

pub fn preset_for(exe: &str) -> Option<Preset> {
    let name = Path::new(exe).file_stem()?.to_str()?.to_lowercase();
    let known: [(&str, Preset); 11] = [
        ("duckstation", Preset { emulator: "DuckStation", args: "-batch -- \"{rom}\"", extensions: "cue,chd,iso,bin,pbp,m3u" }),
        ("pcsx2", Preset { emulator: "PCSX2", args: "-batch -- \"{rom}\"", extensions: "iso,chd,bin,cso,gz" }),
        ("project64", Preset { emulator: "Project64", args: "\"{rom}\"", extensions: "z64,n64,v64" }),
        ("dolphin", Preset { emulator: "Dolphin", args: "-b -e \"{rom}\"", extensions: "iso,gcm,rvz,wbfs,gcz,wad" }),
        ("ppsspp", Preset { emulator: "PPSSPP", args: "\"{rom}\"", extensions: "iso,cso,pbp" }),
        ("mgba", Preset { emulator: "mGBA", args: "\"{rom}\"", extensions: "gba,gb,gbc,sgb" }),
        ("melonds", Preset { emulator: "melonDS", args: "\"{rom}\"", extensions: "nds,dsi" }),
        ("rpcs3", Preset { emulator: "RPCS3", args: "\"{rom}\"", extensions: "iso,pkg" }),
        ("cemu", Preset { emulator: "Cemu", args: "-g \"{rom}\"", extensions: "wua,wud,wux,rpx" }),
        ("ryujinx", Preset { emulator: "Ryujinx", args: "\"{rom}\"", extensions: "nsp,xci,nca" }),
        ("citra", Preset { emulator: "Citra", args: "\"{rom}\"", extensions: "3ds,cia,cxi" }),
    ];
    known.into_iter().find(|(key, _)| name.contains(key)).map(|(_, p)| p)
}

pub const DEFAULT_EXTENSIONS: &str =
    "iso,cue,chd,z64,n64,v64,nes,sfc,smc,gba,gbc,gb,nds,3ds,nsp,xci,rvz,gcm,wbfs,cso,pbp";

const MAX_FOLDER_GAMES: usize = 500;

/// Archivos de juego de una carpeta (hasta 4 niveles de profundidad). Si hay un `.cue`,
/// se ignora el `.bin` de mismo nombre para no duplicar el juego.
pub fn scan_folder(folder: &Path, extensions: &str) -> Vec<PathBuf> {
    let wanted: HashSet<String> = extensions
        .split([',', ';', ' '])
        .map(|e| e.trim().trim_start_matches('.').to_lowercase())
        .filter(|e| !e.is_empty())
        .collect();
    let mut found = Vec::new();
    let mut stack = vec![(folder.to_path_buf(), 0u8)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(read) = fs::read_dir(&dir) else { continue };
        for entry in read.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if depth < 4 {
                    stack.push((path, depth + 1));
                }
            } else if path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| wanted.contains(&e.to_lowercase()))
            {
                found.push(path);
            }
        }
    }
    let cues: HashSet<PathBuf> = found
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("cue")))
        .map(|p| p.with_extension(""))
        .collect();
    found.retain(|p| !(p.extension().is_some_and(|e| e.eq_ignore_ascii_case("bin")) && cues.contains(&p.with_extension(""))));
    found.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    found.truncate(MAX_FOLDER_GAMES);
    found
}

/// Nombre legible a partir de un nombre de archivo: «super_mario-64» → «super mario 64».
pub fn name_from_path(path: &str) -> String {
    let stem = Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or("Juego");
    let cleaned: Vec<&str> = stem.split(['_', '-', '.']).filter(|p| !p.is_empty()).collect();
    if cleaned.is_empty() { stem.to_string() } else { cleaned.join(" ") }
}

// ------------------------------------------------------------ formulario

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum FormMode {
    /// Un programa (.exe, acceso directo…).
    #[default]
    Program,
    /// Una ROM con su emulador.
    Rom,
    /// Todas las ROM de una carpeta con un mismo emulador.
    Folder,
}

/// Campos del formulario «Añadir juego». Lo usan las dos aplicaciones.
#[derive(Default, Clone)]
pub struct GameForm {
    /// Id del juego que se edita (None = juego nuevo).
    pub editing: Option<String>,
    pub mode: FormMode,
    pub name: String,
    pub exe: String,
    pub args: String,
    pub rom: String,
    pub folder: String,
    pub extensions: String,
    /// Portada vertical opcional (ruta de una imagen).
    pub cover: String,
    /// Imagen horizontal opcional (ruta de una imagen).
    pub banner: String,
    pub error: Option<String>,
}

impl GameForm {
    pub fn from_game(game: &CustomGame) -> Self {
        Self {
            editing: Some(game.id.clone()),
            mode: if game.rom.is_some() { FormMode::Rom } else { FormMode::Program },
            name: game.name.clone(),
            exe: game.exe.clone(),
            args: game.args.clone(),
            rom: game.rom.clone().unwrap_or_default(),
            ..Default::default()
        }
    }

    /// Al elegir el ejecutable de un emulador conocido se rellena la plantilla de argumentos.
    pub fn apply_preset(&mut self) {
        if self.mode == FormMode::Program {
            return;
        }
        if let Some(preset) = preset_for(&self.exe) {
            self.args = preset.args.to_string();
            self.extensions = preset.extensions.to_string();
        } else if self.args.trim().is_empty() {
            self.args = "\"{rom}\"".to_string();
        }
        if self.extensions.trim().is_empty() {
            self.extensions = DEFAULT_EXTENSIONS.to_string();
        }
    }

    /// Valida y crea el/los juegos. `existing` evita duplicados.
    pub fn build(&self, existing: &[CustomGame]) -> Result<Vec<CustomGame>, String> {
        let exe = self.exe.trim().trim_matches('"').to_string();
        if exe.is_empty() {
            return Err(match self.mode {
                FormMode::Program => "Elige el programa que quieres añadir.".into(),
                _ => "Elige el emulador.".into(),
            });
        }
        if !Path::new(&exe).is_file() {
            return Err("El programa elegido no existe.".into());
        }
        if self.mode != FormMode::Folder {
            for (label, path) in [("vertical", &self.cover), ("horizontal", &self.banner)] {
                if !path.trim().is_empty() {
                    check_image(path).map_err(|e| format!("Imagen {label}: {e}"))?;
                }
            }
        }
        let taken: HashSet<&str> = existing
            .iter()
            .filter(|g| self.editing.as_deref() != Some(g.id.as_str()))
            .map(|g| g.id.as_str())
            .collect();
        let new = |name: &str, rom: Option<String>| CustomGame {
            id: self.editing.clone().unwrap_or_else(|| make_id(&exe, rom.as_deref())),
            name: name.to_string(),
            exe: exe.clone(),
            args: self.args.trim().to_string(),
            rom,
            work_dir: None,
        };

        match self.mode {
            FormMode::Program => {
                let name = if self.name.trim().is_empty() { name_from_path(&exe) } else { self.name.trim().to_string() };
                let game = new(&name, None);
                if taken.contains(game.id.as_str()) {
                    return Err("Ese programa ya está en tu biblioteca.".into());
                }
                Ok(vec![game])
            }
            FormMode::Rom => {
                let rom = self.rom.trim().trim_matches('"').to_string();
                if rom.is_empty() {
                    return Err("Elige el juego (la ROM o imagen de disco).".into());
                }
                if !Path::new(&rom).is_file() {
                    return Err("El archivo del juego no existe.".into());
                }
                let name = if self.name.trim().is_empty() { name_from_path(&rom) } else { self.name.trim().to_string() };
                let game = new(&name, Some(rom));
                if taken.contains(game.id.as_str()) {
                    return Err("Ese juego ya está en tu biblioteca.".into());
                }
                Ok(vec![game])
            }
            FormMode::Folder => {
                let folder = self.folder.trim().trim_matches('"');
                if !Path::new(folder).is_dir() {
                    return Err("Elige la carpeta con los juegos.".into());
                }
                let exts = if self.extensions.trim().is_empty() { DEFAULT_EXTENSIONS } else { self.extensions.trim() };
                let files = scan_folder(Path::new(folder), exts);
                if files.is_empty() {
                    return Err(format!("No encontré juegos con las extensiones: {exts}."));
                }
                let games: Vec<CustomGame> = files
                    .iter()
                    .map(|p| {
                        let rom = p.to_string_lossy().to_string();
                        new(&name_from_path(&rom), Some(rom))
                    })
                    .filter(|g| !taken.contains(g.id.as_str()))
                    .collect();
                if games.is_empty() {
                    return Err("Todos los juegos de esa carpeta ya estaban en tu biblioteca.".into());
                }
                Ok(games)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pcl-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn splits_quoted_arguments() {
        assert_eq!(split_args(r#"-batch -- "C:\Mis juegos\a b.iso""#), ["-batch", "--", r"C:\Mis juegos\a b.iso"]);
        assert_eq!(split_args("  "), Vec::<String>::new());
        assert_eq!(split_args(r#""" x"#), ["", "x"]);
    }

    #[test]
    fn rom_is_substituted_or_appended() {
        let mut g = CustomGame {
            id: "x".into(),
            name: "x".into(),
            exe: "emu.exe".into(),
            args: "-f \"{rom}\"".into(),
            rom: Some(r"C:\roms\mi juego.z64".into()),
            work_dir: None,
        };
        assert_eq!(g.command_args(), ["-f", r"C:\roms\mi juego.z64"]);
        g.args = "-f".into();
        assert_eq!(g.command_args(), ["-f", r"C:\roms\mi juego.z64"]);
        g.rom = None;
        assert_eq!(g.command_args(), ["-f"]);
    }

    #[test]
    fn ids_are_stable_and_distinct() {
        assert_eq!(make_id(r"C:\A.exe", None), make_id(r"c:\a.exe", None));
        assert_ne!(make_id(r"C:\A.exe", None), make_id(r"C:\A.exe", Some("rom")));
    }

    #[test]
    fn check_image_detects_content_not_extension() {
        let dir = temp_dir("img");
        let avif = dir.join("falsa.jpg");
        fs::write(&avif, [0, 0, 0, 0x20, b'f', b't', b'y', b'p', b'a', b'v', b'i', b'f', 0, 0, 0, 0]).unwrap();
        assert!(check_image(&avif.to_string_lossy()).unwrap_err().contains("AVIF"));
        let png = dir.join("buena.jpg"); // PNG con extensión equivocada
        image::RgbaImage::new(2, 2).save_with_format(&png, image::ImageFormat::Png).unwrap();
        assert!(check_image(&png.to_string_lossy()).is_ok());
        assert!(check_image(&dir.join("no-existe.png").to_string_lossy()).is_err());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn presets_by_emulator_name() {
        assert_eq!(preset_for(r"C:\x\duckstation-qt-x64-ReleaseLTCG.exe").unwrap().emulator, "DuckStation");
        assert_eq!(preset_for(r"C:\x\Project64.exe").unwrap().args, "\"{rom}\"");
        assert!(preset_for(r"C:\x\juego.exe").is_none());
    }

    #[test]
    fn folder_scan_filters_and_skips_bin_with_cue() {
        let dir = temp_dir("scan");
        fs::create_dir_all(dir.join("sub")).unwrap();
        for f in ["a.iso", "b.txt", "sub/c.Z64", "sub/d.cue", "sub/d.bin"] {
            fs::write(dir.join(f), b"x").unwrap();
        }
        let found: Vec<String> = scan_folder(&dir, "iso, z64 ,cue,bin")
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        assert_eq!(found, ["a.iso", "c.Z64", "d.cue"]);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn launches_a_program_and_reports_missing_files() {
        let cmd = std::env::var("ComSpec").unwrap_or_else(|_| r"C:\Windows\System32\cmd.exe".into());
        let game = CustomGame {
            id: "x".into(),
            name: "x".into(),
            exe: cmd,
            args: "/c exit 0".into(),
            rom: None,
            work_dir: None,
        };
        assert!(game.launch().is_ok());
        let missing = CustomGame { exe: r"C:
o\existe.exe".into(), ..game.clone() };
        assert!(missing.launch().unwrap_err().contains("no se encontró el programa"));
        let no_rom = CustomGame { rom: Some(r"C:
o\existe.iso".into()), ..game };
        assert!(no_rom.launch().unwrap_err().contains("no se encontró el juego"));
    }

    #[test]
    fn form_builds_and_validates() {
        let dir = temp_dir("form");
        let exe = dir.join("juego_uno-v2.exe");
        fs::write(&exe, b"x").unwrap();
        let mut form = GameForm { exe: exe.to_string_lossy().to_string(), ..Default::default() };
        let games = form.build(&[]).unwrap();
        assert_eq!(games[0].name, "juego uno v2");
        // duplicado
        assert!(form.build(&games).is_err());
        // al editar el mismo juego no cuenta como duplicado
        form.editing = Some(games[0].id.clone());
        assert!(form.build(&games).is_ok());
        // sin programa
        assert!(GameForm::default().build(&[]).is_err());
        // carpeta
        fs::write(dir.join("a.iso"), b"x").unwrap();
        let folder = GameForm {
            mode: FormMode::Folder,
            exe: exe.to_string_lossy().to_string(),
            folder: dir.to_string_lossy().to_string(),
            extensions: "iso".into(),
            ..Default::default()
        };
        assert_eq!(folder.build(&[]).unwrap().len(), 1);
        let _ = fs::remove_dir_all(dir);
    }
}
