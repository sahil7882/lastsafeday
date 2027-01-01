//! Gives the Windows program its name and version, which Windows shows under "Details".
//! On other systems it does nothing.

use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    let var = |name: &str| std::env::var(name);
    let version = var("CARGO_PKG_VERSION")?;
    let description = var("CARGO_PKG_DESCRIPTION")?;
    let numbers = ["MAJOR", "MINOR", "PATCH"].map(|n| var(&format!("CARGO_PKG_VERSION_{n}")));
    let [major, minor, patch] = numbers;
    let numbers = format!("{},{},{},0", major?, minor?, patch?);
    // 0409 is English and 04B0 is Unicode.
    let details = format!(
        r#"#pragma code_page(65001)
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "ProductName", "lastsafeday"
      VALUE "ProductVersion", "{version}"
      VALUE "FileVersion", "{version}"
      VALUE "FileDescription", "{description}"
      VALUE "OriginalFilename", "lastsafeday.exe"
      VALUE "LegalCopyright", "Copyright (c) 2026 Sahil, MIT License"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let file = Path::new(&var("OUT_DIR")?).join("details.rc");
    std::fs::write(&file, details)?;
    // Only for this program: the desktop app has its own. Without the tool for it, the
    // program is built without the details.
    embed_resource::compile_for(&file, ["lastsafeday"], embed_resource::NONE)
        .manifest_optional()?;
    Ok(())
}
