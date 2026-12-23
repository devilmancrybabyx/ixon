fn main() {
    println!("cargo:rerun-if-changed=../../assets/app_icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/app_icon.ico");
        res.set("ProductName", "ixon");
        res.set("FileDescription", "ixon — Windows Icon Customizer");
        res.set("LegalCopyright", "Copyright (c) 2026 devilmancrybabyx");
        if let Err(err) = res.compile() {
            println!("cargo:warning=failed to embed windows icon/resources: {err}");
        }
    }
}
