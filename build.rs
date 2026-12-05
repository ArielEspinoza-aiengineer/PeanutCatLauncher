// Incrusta el icono del gato y los metadatos en el .exe de Windows.
fn main() {
    println!("cargo:rerun-if-changed=assets/peanut_cat.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/peanut_cat.ico")
            .set("ProductName", "PeanutCatLauncher")
            .set("FileDescription", "PeanutCatLauncher")
            .set("OriginalFilename", "PeanutCatLauncher.exe");
        res.compile().expect("no se pudo incrustar el icono");
    }
}
