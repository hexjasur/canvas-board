fn main() {
    println!("cargo:rerun-if-changed=assets/icons/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/icons/icon.ico")
            .set("ProductName", "Canvas Board")
            .set("FileDescription", "Canvas Board")
            .compile()
            .expect("icon and version of the .exe");
    }
}
