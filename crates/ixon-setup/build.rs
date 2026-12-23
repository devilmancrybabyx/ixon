use std::path::PathBuf;

const UAC_MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="requireAdministrator" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
</assembly>
"#;

fn main() {
    println!("cargo:rerun-if-env-changed=IXON_EMBED_BIN");
    println!("cargo:rerun-if-changed=../../assets/app_icon.ico");
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let candidate = std::env::var_os("IXON_EMBED_BIN")
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest_dir.join("../../target/release/ixon.exe"));
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default());
    let embedded = out_dir.join("embedded_ixon.bin");

    if candidate.exists() {
        println!("cargo:rerun-if-changed={}", candidate.display());
        let _ = std::fs::copy(&candidate, &embedded);
    } else {
        // Placeholder during `cargo check` before `ixon.exe` is built.
        let _ = std::fs::write(&embedded, b"");
    }

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/app_icon.ico");
        res.set_manifest(UAC_MANIFEST);
        res.set("ProductName", "ixon Setup");
        res.set("FileDescription", "ixon Installer — Windows Icon Customizer");
        res.set("LegalCopyright", "Copyright (c) 2026 devilmancrybabyx");
        if let Err(err) = res.compile() {
            println!("cargo:warning=failed to embed installer icon/manifest: {err}");
        }
    }
}
