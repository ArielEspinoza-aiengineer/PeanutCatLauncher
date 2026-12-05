//! PeanutCatLauncher Accesible
//!
//! Versión aparte del launcher pensada para lectores de pantalla (NVDA, Narrador, JAWS):
//! una sola columna con controles estándar (que egui expone por UI Automation vía AccessKit),
//! uso completo con teclado y anuncios hablados de lo que pasa.
//!
//! Reutiliza, sin modificarlos, los módulos que leen la biblioteca de Steam/Epic,
//! las preferencias y las descripciones del launcher visual. Ambos comparten
//! favoritos e historial.

// Sin ventana de consola en compilaciones release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[allow(dead_code)]
#[path = "../art.rs"]
mod art;
#[allow(dead_code)]
#[path = "../config.rs"]
mod config;
#[allow(dead_code)]
#[path = "../library/mod.rs"]
mod library;

mod app;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("PeanutCatLauncher Accesible")
            .with_app_id("PeanutCatLauncherAccesible")
            .with_icon(load_icon())
            .with_inner_size([960.0, 780.0])
            .with_min_inner_size([560.0, 440.0]),
        ..Default::default()
    };
    eframe::run_native(
        "PeanutCatLauncher Accesible",
        options,
        Box::new(|cc| Ok(Box::new(app::AccessibleApp::new(cc)))),
    )
}

fn load_icon() -> eframe::egui::IconData {
    let img = image::load_from_memory(include_bytes!("../../assets/peanut_cat.png"))
        .expect("icono inválido")
        .into_rgba8();
    let (width, height) = img.dimensions();
    eframe::egui::IconData { rgba: img.into_raw(), width, height }
}
