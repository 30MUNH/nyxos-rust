fn main() {
    println!("cargo:rerun-if-changed=assets/nyxos-app-icon.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/nyxos-app-icon.ico")
            .set("ProductName", "NyxOS")
            .set("FileDescription", "NyxOS desktop")
            .compile()
            .expect("Cannot embed NyxOS icon");
    }
}
