// Sin ventana de consola en compilaciones release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod art;
mod config;
mod icons;
mod imgcache;
mod library;

fn main() -> eframe::Result {
    // `PeanutCatLauncher --list` imprime la biblioteca detectada (útil para depurar).
    if std::env::args().any(|a| a == "--list") {
        let result = library::scan_all();
        for g in &result.games {
            let logros = g.achievements.as_ref().map_or("sin logros".into(), |a| format!("logros {}/{}", a.unlocked, a.total()));
            let estado = g.update.map_or("al día", |u| u.description());
            println!("[{}] {} -> {} ({} portadas, {logros}, {estado})", g.source.label(), g.name, g.launch_uri, g.covers.len());
        }
        for w in &result.warnings {
            eprintln!("Aviso: {w}");
        }
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("PeanutCatLauncher")
            .with_app_id("PeanutCatLauncher")
            .with_icon(load_icon())
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([720.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "PeanutCatLauncher",
        options,
        Box::new(|cc| Ok(Box::new(app::LauncherApp::new(cc)))),
    )
}

/// Icono de la ventana y la barra de tareas (el gato cacahuete).
fn load_icon() -> eframe::egui::IconData {
    let img = image::load_from_memory(include_bytes!("../assets/peanut_cat.png"))
        .expect("icono inválido")
        .into_rgba8();
    let (width, height) = img.dimensions();
    eframe::egui::IconData { rgba: img.into_raw(), width, height }
}
