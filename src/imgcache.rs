//! Cargador de imágenes con caché en disco.
//!
//! - Las imágenes de internet se descargan una sola vez y se guardan reducidas en
//!   `%LOCALAPPDATA%\PeanutCatLauncher\cache\images`.
//! - Las imágenes enormes (p. ej. banners de 3840 px de Steam) se reducen a 1920×1080 como máximo.
//! - Las URLs que no existen (404) se recuerdan unos días para no volver a pedirlas.
//! - Un grupo fijo de hilos hace descarga + decodificación sin bloquear la interfaz.
//!
//! Se registra en egui como un `ImageLoader` más, así que `try_load_texture` lo usa
//! automáticamente para las URIs `file://` y `https://`.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, SystemTime};

use eframe::egui::{
    self, ColorImage,
    load::{ImageLoadResult, ImageLoader, ImagePoll, LoadError, SizeHint},
};
use image::{DynamicImage, GenericImageView};

const MAX_W: u32 = 1920;
const MAX_H: u32 = 1080;
const WORKERS: usize = 6;
const FAIL_TTL: Duration = Duration::from_secs(3 * 24 * 3600);

enum State {
    Pending,
    Ready(Arc<ColorImage>),
    Failed(String),
}

pub struct CachedImageLoader {
    state: Arc<Mutex<HashMap<String, State>>>,
    jobs: Mutex<mpsc::Sender<String>>,
}

impl CachedImageLoader {
    pub fn new(ctx: egui::Context) -> Self {
        let state: Arc<Mutex<HashMap<String, State>>> = Arc::default();
        let (tx, rx) = mpsc::channel::<String>();
        let rx = Arc::new(Mutex::new(rx));
        let dir = cache_dir();
        let _ = fs::create_dir_all(&dir);
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .user_agent("PeanutCatLauncher/0.1")
            .build()
            .into();

        for n in 0..WORKERS {
            let (rx, state, ctx, dir, agent) = (rx.clone(), state.clone(), ctx.clone(), dir.clone(), agent.clone());
            let _ = std::thread::Builder::new().name(format!("imgcache-{n}")).spawn(move || {
                loop {
                    let next = rx.lock().ok().and_then(|r| r.recv().ok());
                    let Some(uri) = next else { break };
                    let result = load_uri(&agent, &dir, &uri);
                    if let Ok(mut map) = state.lock() {
                        // Si se olvidó mientras cargaba (p. ej. "Recargar"), no lo reinsertamos.
                        if map.contains_key(&uri) {
                            map.insert(
                                uri,
                                match result {
                                    Ok(img) => State::Ready(Arc::new(img)),
                                    Err(e) => State::Failed(e),
                                },
                            );
                        }
                    }
                    ctx.request_repaint();
                }
            });
        }
        Self { state, jobs: Mutex::new(tx) }
    }
}

impl ImageLoader for CachedImageLoader {
    fn id(&self) -> &str {
        "peanut_cat::CachedImageLoader"
    }

    fn load(&self, _ctx: &egui::Context, uri: &str, _size_hint: SizeHint) -> ImageLoadResult {
        if !(uri.starts_with("file://") || uri.starts_with("https://") || uri.starts_with("http://")) {
            return Err(LoadError::NotSupported);
        }
        let mut map = self.state.lock().map_err(|_| LoadError::Loading("caché bloqueada".into()))?;
        match map.get(uri) {
            Some(State::Ready(img)) => Ok(ImagePoll::Ready { image: img.clone() }),
            Some(State::Pending) => Ok(ImagePoll::Pending { size: None }),
            Some(State::Failed(e)) => Err(LoadError::Loading(e.clone())),
            None => {
                map.insert(uri.to_owned(), State::Pending);
                if let Ok(tx) = self.jobs.lock() {
                    let _ = tx.send(uri.to_owned());
                }
                Ok(ImagePoll::Pending { size: None })
            }
        }
    }

    fn forget(&self, uri: &str) {
        if let Ok(mut map) = self.state.lock() {
            map.remove(uri);
        }
    }

    fn forget_all(&self) {
        if let Ok(mut map) = self.state.lock() {
            map.clear();
        }
    }

    fn byte_size(&self) -> usize {
        self.state.lock().map_or(0, |map| {
            map.values()
                .map(|s| match s {
                    State::Ready(img) => img.pixels().len() * 4,
                    _ => 0,
                })
                .sum()
        })
    }

    fn has_pending(&self) -> bool {
        self.state.lock().is_ok_and(|map| map.values().any(|s| matches!(s, State::Pending)))
    }
}

fn cache_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("PeanutCatLauncher")
        .join("cache")
        .join("images")
}

/// Carga una URI: primero desde la caché, si no, del disco/red (y la guarda reducida).
fn load_uri(agent: &ureq::Agent, dir: &Path, uri: &str) -> Result<ColorImage, String> {
    let local = uri.strip_prefix("file://");
    let key = cache_key(uri, local);
    let fail_marker = dir.join(format!("{key}.fail"));
    if is_fresh(&fail_marker, FAIL_TTL) {
        return Err("imagen no disponible".into());
    }
    for ext in ["jpg", "png"] {
        let cached = dir.join(format!("{key}.{ext}"));
        if cached.is_file() {
            if let Ok(img) = image::open(&cached) {
                return Ok(to_color_image(&img));
            }
        }
    }

    let bytes = match local {
        Some(path) => fs::read(path).map_err(|e| e.to_string())?,
        None => match agent.get(uri).call() {
            Ok(mut resp) => resp.body_mut().with_config().limit(40 * 1024 * 1024).read_to_vec().map_err(|e| e.to_string())?,
            Err(ureq::Error::StatusCode(code)) => {
                if matches!(code, 400..=499) {
                    let _ = fs::write(&fail_marker, code.to_string());
                }
                return Err(format!("HTTP {code}"));
            }
            Err(e) => return Err(e.to_string()), // sin red: se reintentará la próxima vez
        },
    };

    let img = match image::load_from_memory(&bytes) {
        Ok(img) => img,
        Err(e) => {
            if local.is_none() {
                let _ = fs::write(&fail_marker, "decode");
            }
            return Err(e.to_string());
        }
    };

    let (w, h) = img.dimensions();
    let needs_resize = w > MAX_W || h > MAX_H;
    let img = if needs_resize { img.resize(MAX_W, MAX_H, image::imageops::FilterType::Triangle) } else { img };

    // Guardamos en caché lo descargado y lo local que hubo que reducir.
    if local.is_none() || needs_resize {
        save_cached(dir, &key, &img);
    }
    Ok(to_color_image(&img))
}

fn save_cached(dir: &Path, key: &str, img: &DynamicImage) {
    let has_alpha = img.color().has_alpha() && img.to_rgba8().pixels().any(|p| p.0[3] < 255);
    let result = if has_alpha {
        img.save_with_format(dir.join(format!("{key}.png")), image::ImageFormat::Png).map_err(|e| e.to_string())
    } else {
        fs::File::create(dir.join(format!("{key}.jpg")))
            .map_err(|e| e.to_string())
            .and_then(|f| {
                let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(f), 90);
                enc.encode_image(&img.to_rgb8()).map_err(|e| e.to_string())
            })
    };
    if result.is_err() {
        let _ = fs::remove_file(dir.join(format!("{key}.jpg")));
        let _ = fs::remove_file(dir.join(format!("{key}.png")));
    }
}

fn to_color_image(img: &DynamicImage) -> ColorImage {
    let rgba = img.to_rgba8();
    ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw())
}

/// Clave estable (FNV-1a de 64 bits). Para archivos locales incluye tamaño y fecha,
/// así una imagen que cambia en disco se vuelve a procesar.
fn cache_key(uri: &str, local: Option<&str>) -> String {
    let mut text = uri.to_string();
    if let Some(meta) = local.and_then(|p| fs::metadata(p).ok()) {
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        text.push_str(&format!("|{}|{modified}", meta.len()));
    }
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn is_fresh(path: &Path, ttl: Duration) -> bool {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age < ttl)
}
