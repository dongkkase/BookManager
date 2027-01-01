use super::*;

#[derive(Debug,Clone,Copy,Eq,PartialEq)]
pub(super) enum Platform {Mac,Windows,Linux}

pub(super) struct Locations {
    pub(super) active:PathBuf,
    pub(super) older:Vec<PathBuf>,
    pub(super) portable:Option<PathBuf>,
}

impl Locations {
    pub(super) fn system()->Result<Self>{
        let executable=std::env::current_exe()?;
        let bin=executable.parent().context("실행 폴더를 확인할 수 없습니다.")?;
        let platform=if cfg!(target_os="macos"){Platform::Mac}else if cfg!(windows){Platform::Windows}else{Platform::Linux};
        let portable=std::env::var_os("PORTABLE_EXECUTABLE_DIR").filter(|v|!v.is_empty()).map(PathBuf::from);
        Self::resolve(platform,bin,&support(),portable.as_deref())
    }

    fn resolve(platform:Platform,bin:&Path,app_support:&Path,portable:Option<&Path>)->Result<Self>{
        let base=match platform {
            Platform::Windows=>portable.unwrap_or(bin),
            Platform::Linux=>bin,
            Platform::Mac=>bin.ends_with("Contents/MacOS").then(||bin.parent().and_then(Path::parent)).flatten()
                .filter(|p|p.extension().is_some_and(|e|e.eq_ignore_ascii_case("app")))
                .and_then(|bundle|bundle.parent()).unwrap_or(bin),
        };
        ensure!(base.is_absolute(),"실행 폴더의 전체 경로를 확인하세요.");
        let user=app_support.join("BookManager");
        let active=if platform==Platform::Mac{user.join("BookManagerData")}else{base.join("BookManagerData")};
        let mut older=vec![];
        let mut add=|dir:PathBuf|{if dir!=active && !older.contains(&dir){older.push(dir);}};
        let preferred=if platform==Platform::Mac{
            let candidate=base.join("BookManagerData");
            add(candidate.clone());
            add(app_support.join("BookManagerData"));
            add(base.join("data"));
            add(bin.join("BookManagerData"));
            add(bin.join("data"));
            add(user.join("data"));
            (candidate!=active).then_some(candidate)
        }else{
            add(base.join("data"));
            None
        };
        Ok(Self{active,older,portable:preferred})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_first_start_and_reopen_keep_the_catalog_outside_app_data() -> Result<()> {
        for portable_at_root in [false, true] {
            let temp = tempfile::tempdir()?;
            let local = temp.path().join("AppData/Local");
            let bin = local.join("Programs/BookManager");
            fs::create_dir_all(&bin)?;
            let dirs = Locations::resolve(Platform::Windows, &bin, &local, portable_at_root.then_some(local.as_path()))?;
            let app_data = windows_profile(&local, Some(&dirs.active));
            assert_eq!(app_data, local.join(if portable_at_root { "BookManagerAppData" } else { "BookManagerData" }));
            ensure_private(&app_data)?;
            fs::write(app_data.join("workspace.json"), b"{}")?;
            assert_eq!(migration::install(&dirs, false)?, migration::Origin::Created);
            assert!(dirs.active.join("library.db").is_file() && dirs.active.join("config.json").is_file());
            let settings = crate::import::settings(&dirs.active.join("config.json"), &dirs.active)?;
            assert_eq!(settings["thumbnail_directory"], serde_json::json!(dirs.active.join("thumbnails")));
            assert!(!app_data.join("library.db").exists());
            assert!(!dirs.active.join("workspace.json").exists());
            assert_eq!(windows_profile(&local, Some(&dirs.active)), app_data);
            assert_eq!(migration::install(&dirs, false)?, migration::Origin::Existing);
            assert_eq!(fs::read(app_data.join("workspace.json"))?, b"{}");
        }
        Ok(())
    }

    #[test]
    fn bundle_portable_and_installed_paths_follow_the_existing_desktop_app()->Result<()>{
        let home=tempfile::tempdir()?;
        let support=home.path().join("Application Support");
        let portable=home.path().join("portable");
        let runtime=home.path().join("tmp");
        let mac=Locations::resolve(Platform::Mac,&portable.join("Reader.app/Contents/MacOS"),&support,Some(&runtime))?;
        assert_eq!(mac.active,support.join("BookManager/BookManagerData"));
        assert_eq!(mac.portable,Some(portable.join("BookManagerData")));
        assert_eq!(mac.older,vec![portable.join("BookManagerData"),support.join("BookManagerData"),portable.join("data"),
            portable.join("Reader.app/Contents/MacOS/BookManagerData"),portable.join("Reader.app/Contents/MacOS/data"),
            support.join("BookManager/data")]);
        let windows=Locations::resolve(Platform::Windows,&runtime,&support,Some(&portable))?;
        assert_eq!(windows.active,portable.join("BookManagerData"));
        assert_eq!(windows.older,vec![portable.join("data")]);
        let linux=Locations::resolve(Platform::Linux,&runtime,&support,Some(&portable))?;
        assert_eq!(linux.active,runtime.join("BookManagerData"));
        assert_eq!(linux.older,vec![runtime.join("data")]);
        Ok(())
    }
}
