//! Extra resources for the portable Windows executable produced on macOS.
use std::{env,fs,path::PathBuf,process::Command};

fn main() {
    println!("cargo:rustc-check-cfg=cfg(bookmanager_windows_bundle)");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=BOOKMANAGER_WINDOWS_BUNDLE");
    if env::var_os("BOOKMANAGER_WINDOWS_BUNDLE").is_none() {
        return;
    }
    assert_eq!(env::var("TARGET").unwrap(), "x86_64-pc-windows-gnullvm");
    assert_eq!(env::var("PROFILE").unwrap(), "release");
    assert!(env::var_os("CARGO_FEATURE_VISUAL_CHECKS").is_none());
    println!("cargo:rerun-if-changed=backup/legacy2/app.ico");
    println!("cargo:rerun-if-changed=dist/bookmanager-web-client.zip");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let rc = out.join("bookmanager.rc");
    let object = out.join("bookmanager-res.o");
    let version = env!("CARGO_PKG_VERSION");
    let components:Vec<_> = version.split('.').map(|v| v.parse::<u16>().expect("Windows version")).collect();
    assert_eq!(components.len(), 3);
    let numbers = version.replace('.', ",");
    fs::write(&rc, format!(r#"1 ICON "backup/legacy2/app.ico"
1 VERSIONINFO
FILEVERSION {numbers},0
PRODUCTVERSION {numbers},0
FILEOS 0x40004
FILETYPE 1
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "FileDescription", "BookManager"
            VALUE "FileVersion", "{version}"
            VALUE "OriginalFilename", "BookManager.exe"
            VALUE "ProductName", "BookManager"
            VALUE "ProductVersion", "{version}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 1200
    END
END
"#)).unwrap();
    let status = Command::new("x86_64-w64-mingw32-windres")
        .args(["-I", ".", "-i"]).arg(rc).args(["-O", "coff", "-o"]).arg(&object)
        .status().expect("LLVM-MinGW windres");
    assert!(status.success(), "Windows resource compilation failed");
    println!("cargo:rustc-link-arg-bin=bookmanager-native={}", object.display());
    println!("cargo:rustc-cfg=bookmanager_windows_bundle");
}
