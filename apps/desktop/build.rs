//! Puts the icon, the manifest and the version into the executable.

use std::path::Path;
use std::{env, fs};

/// Libraries only the open window or a rare job needs. They are loaded at the first call, so that in the notification
/// area the program carries nothing it does not use.
const LATER: [&str; 6] = [
    "dwmapi",
    "dwrite",
    "imm32",
    "powrprof",
    "uiautomationcore",
    "winhttp",
];

fn main() {
    for lib in LATER {
        println!("cargo::rustc-link-arg-bins=/DELAYLOAD:{lib}.dll");
    }
    println!("cargo::rustc-link-arg-bins=delayimp.lib");
    // the test build of the binary uses none of them, and the linker would remark on that
    println!("cargo::rustc-link-arg-bins=/IGNORE:4199");
    println!("cargo::rerun-if-changed=app.manifest");
    println!("cargo::rerun-if-changed=icons/icon.ico");
    let version = env::var("CARGO_PKG_VERSION").expect("cargo sets it");
    let numbers = format!("{},0", version.replace('.', ","));
    let out = env::var("OUT_DIR").expect("cargo sets it");
    let script = Path::new(&out).join("app.rc");
    // Icon 1 is the one Explorer and the window use; manifest 1 is the one Windows reads when the program starts.
    let text = format!(
        r#"#pragma code_page(65001)
1 ICON "icons/icon.ico"
1 24 "app.manifest"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "FileDescription", "CaseControl"
      VALUE "FileVersion", "{version}"
      VALUE "LegalCopyright", "GPL-2.0-or-later"
      VALUE "ProductName", "CaseControl"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    fs::write(&script, text).expect("the build folder is writable");
    embed_resource::compile(&script, embed_resource::NONE)
        .manifest_required()
        .expect("the resource compiler of the Windows SDK works");
}
