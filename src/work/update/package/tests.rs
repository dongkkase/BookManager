use super::*;
use std::io::Cursor;
use zip::{ZipWriter,write::SimpleFileOptions};

fn archive(items:&[(&str,&[u8])])->Cursor<Vec<u8>> {
    let mut writer=ZipWriter::new(Cursor::new(Vec::new()));
    for (name,body) in items{
        writer.start_file(*name,SimpleFileOptions::default()).unwrap();
        writer.write_all(body).unwrap();
    }
    writer.finish().unwrap()
}

#[test]
fn only_enclosed_native_layouts_with_the_exact_manifest(){
    let dir=tempfile::tempdir().unwrap();
    let platform=Platform::Windows;
    let v=Version([20,1,0]);
    let need=format::manifest(v,platform.name().unwrap());
    let dest=dir.path().join("prepared");
    let data=archive(&[(MANIFEST,need.as_bytes()),(EXE,b"fixture")]);
    unzip(platform,data.clone(),&dest,v,&Progress::default()).unwrap();
    assert_eq!(fs::read(dest.join(EXE)).unwrap(),b"fixture");
    assert_eq!(unzip(platform,data.clone(),&dest,v,&Progress::default()),Err(Issue::Write));
    assert_eq!(unzip(platform,data.clone(),&dir.path().join("wrong"),Version([22,0,1]),&Progress::default()),Err(Issue::Identity));
    let stop=Progress::default();
    stop.cancel();
    assert_eq!(unzip(platform,data,&dir.path().join("stop"),v,&stop),Err(Issue::Cancelled));
    let bad=archive(&[(MANIFEST,need.as_bytes()),("../outside",b"no")]);
    assert_eq!(unzip(platform,bad,&dir.path().join("escape"),v,&Progress::default()),Err(Issue::Archive));
    assert!(!dir.path().join("outside").exists());
    let missing=archive(&[(MANIFEST,need.as_bytes())]);
    assert_eq!(unzip(platform,missing,&dir.path().join("missing"),v,&Progress::default()),Err(Issue::Archive));
    let mut writer=ZipWriter::new(Cursor::new(Vec::new()));
    writer.add_symlink(EXE,"../no",SimpleFileOptions::default()).unwrap();
    assert_eq!(unzip(platform,writer.finish().unwrap(),&dir.path().join("link"),v,&Progress::default()),Err(Issue::Archive));
}

#[test]
fn mac_update_preserves_the_stapled_ticket_separately_from_the_resource_seal(){
    let dir=tempfile::tempdir().unwrap();
    let platform=Platform::Mac;
    let v=Version::current();
    let manifest=format::manifest(v,platform.name().unwrap());
    let mark=format!("{ID}\n");
    let ticket="BookManager.app/Contents/CodeResources";
    let seal="BookManager.app/Contents/_CodeSignature/CodeResources";
    let sample=archive(&[(MANIFEST,manifest.as_bytes()),
        ("BookManager.app/Contents/MacOS/BookManager",b"fixture"),
        ("BookManager.app/Contents/Info.plist",b"plist"),
        ("BookManager.app/Contents/Resources/bookmanager-build",mark.as_bytes()),
        (ticket,b"ticket"),(seal,b"seal")]);
    let dest=dir.path().join("out");
    unzip(platform,sample,&dest,v,&Progress::default()).unwrap();
    assert_eq!(fs::read(dest.join(ticket)).unwrap(),b"ticket");
    assert_eq!(fs::read(dest.join(seal)).unwrap(),b"seal");
    for invalid in ["Contents/CodeResources/extra","Contents/CodeResources.bak","Contents/Resources/CodeResources"] {
        assert!(!platform.accepts(&format!("{MAC}/{invalid}")));
    }
    assert!(!Platform::Windows.accepts(ticket));
}

#[test]
fn mac_native_marker_is_required_and_binaries_are_checked_before_launch(){
    let dir=tempfile::tempdir().unwrap();
    let base=dir.path().canonicalize().unwrap();
    let app=base.join(MAC);
    let executable=app.join(BINARY);
    fs::create_dir_all(app.join("Contents/Resources")).unwrap();
    fs::create_dir_all(executable.parent().unwrap()).unwrap();
    fs::write(&executable,b"fixture").unwrap();
    fs::write(app.join("Contents/Info.plist"),b"fixture").unwrap();
    assert_eq!(installed(Platform::Mac,&executable),Err(Issue::Identity));
    fs::write(app.join(MARKER),b"com.bookmanager.native.qa\n").unwrap();
    assert_eq!(installed(Platform::Mac,&executable),Err(Issue::Identity));
    fs::write(app.join(MARKER),format!("{ID}\n")).unwrap();
    assert_eq!(installed(Platform::Mac,&executable),Ok(app));
    assert_eq!(installed(Platform::Windows,&executable),Err(Issue::Development));
    assert_eq!(installed(Platform::Mac,&base.join("missing")),Err(Issue::Target));
    assert_eq!(verify_pe(Cursor::new(b"ZIP")),Err(Issue::Identity));
    let mut pe=[0;96];
    pe[..2].copy_from_slice(b"MZ");
    pe[60]=64;
    pe[64..68].copy_from_slice(b"PE\0\0");
    assert_eq!(verify_pe(Cursor::new(pe)),Err(Issue::Identity));
    let tag:u16=if cfg!(target_arch="aarch64"){0xaa64}else{0x8664};
    pe[68..70].copy_from_slice(&tag.to_le_bytes());
    assert!(verify_pe(Cursor::new(pe)).is_ok());
    assert_eq!(Platform::Mac.name_for_arch("universal"),Some("BookManager-native-mac-universal.zip"));
    assert_eq!(Platform::Mac.name_for_arch("x86_64"),Some("BookManager-native-mac-x64.zip"));
    assert_eq!(Platform::Mac.name_for_arch("aarch64"),Some("BookManager-native-mac-arm64.zip"));
    assert_eq!(Platform::Windows.name_for_arch("universal"),None);
    assert_eq!(Platform::Windows.name_for_arch("x86_64"),Some("BookManager-native-win-x64.zip"));
    for resource in ["README.md","gpui_platform_apple/LICENSE-APACHE","gpui_renderer_d3d11/LICENSE-APACHE"] {
        assert!(Platform::Mac.accepts(&format!("BookManager.app/Contents/Resources/third_party/{resource}")));
    }
    for member in ["BookManager.app/Contents/Resources/third_party/other/LICENSE-APACHE",
        "BookManager.app/Contents/Resources/third_party/gpui_platform_apple/../README.md",
        "../BookManager.app","BookManager.app/Contents/MacOS/File","BookManager.app/Contents/Resources/assets/../file.txt",
        "x","BookManager.app/Contents/Resources/assets/a:stream.txt","BookManager.app/Contents/Resources/assets/a.exe"]{
        assert!(!Platform::Mac.accepts(member));
    }
}
#[test]
#[ignore="requires a locally built, disposable native package"]
fn inspect_test_build_without_installing_or_launching_it(){
    let platform=Platform::current().unwrap();
    let fixture=PathBuf::from(std::env::var_os("BM_NATIVE_TEST_ZIP").unwrap()).canonicalize().unwrap();
    let base=PathBuf::from(".cache/native-dev").canonicalize().unwrap();
    assert!(fixture.starts_with(&base) && fixture.file_name()==Some(platform.name().unwrap().as_ref()));
    let output=tempfile::tempdir_in(base).unwrap();
    let dest=output.path().join("staging");
    let version=Version::current();
    unzip(platform,fs::File::open(fixture).unwrap(),&dest,version,&Progress::default()).unwrap();
    verify(&dest.join(platform.entry()),version).unwrap();
}
