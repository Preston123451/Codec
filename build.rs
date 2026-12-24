fn main() {
    println!("cargo:rerun-if-changed=assets/codec.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/codec.ico").set("ProductName", "Codec").set("FileDescription", "Codec");
        res.compile().expect("could not embed the icon");
    }
}