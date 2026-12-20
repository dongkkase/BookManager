//! A viewer is a program selected in preferences, never a shell command.
//! Book names are passed as one absolute path, even when they contain spaces.
use super::*;
use anyhow::Context;
use std::{fs,io,path::PathBuf,process::{Command,Stdio}};

pub(crate) const TYPES:[&str;4]=["comic","epub","pdf","text"];
pub(crate) const TITLES:[&str;4]=["만화","EPUB","PDF","텍스트"];

#[derive(Debug)]
enum Program {
    #[cfg(target_os="macos")]
    Bundle(PathBuf),
    Binary(PathBuf),
}

fn is_self(executable:&Path,candidate:&Path)->bool {
    let same=|a:&Path,b:&Path|a==b || cfg!(windows) && a.as_os_str().eq_ignore_ascii_case(b.as_os_str());
    if same(executable,candidate) {return true;}
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let (Ok(a),Ok(b))=(executable.metadata(),candidate.metadata())
            && a.dev()==b.dev() && a.ino()==b.ino() {return true;}
    }
    #[cfg(target_os="macos")]
    {
        use objc2_foundation::{NSBundle,NSURL};
        let bundle=|p:&Path|p.extension().is_some_and(|ext|ext.eq_ignore_ascii_case("app"));
        if let Some(parent)=executable.ancestors().find(|p|bundle(p)) && candidate.starts_with(parent) {return true;}
        if let Some(other)=candidate.ancestors().find(|p|bundle(p))
            && let Some(url)=NSURL::from_directory_path(other)
            && let Some(id)=NSBundle::bundleWithURL(&url).and_then(|app|app.bundleIdentifier())
            && matches!(id.to_string().as_str(),"com.bookmanager.native"|"com.bookmanager.app"|"com.bookmanager.native.qa") {
            return true;
        }
    }
    #[cfg(windows)]
    if candidate.file_name().is_some_and(|name|["bookmanager.exe","bookmanager-native.exe"]
        .iter().any(|known|name.eq_ignore_ascii_case(known))) {return true;}
    false
}

fn program(path:&Path)->Result<Option<Program>> {
    ensure!(path.is_absolute(),"뷰어 프로그램의 전체 경로를 선택하세요.");
    let canonical=path.canonicalize().context("설정한 뷰어를 찾을 수 없습니다. 경로를 다시 선택하세요.")?;
    let exe=std::env::current_exe()?.canonicalize()?;
    if is_self(&exe,&canonical) {return Ok(None);}
    #[cfg(target_os="macos")]
    {
        if canonical.is_dir() && canonical.extension().is_some_and(|ext|ext.eq_ignore_ascii_case("app")) {
            ensure!(canonical.join("Contents/Info.plist").is_file() && canonical.join("Contents/MacOS").is_dir(),
                "뷰어로 사용할 응용 프로그램을 선택하세요.");
            return Ok(Some(Program::Bundle(canonical)));
        }
        ensure!(canonical.parent().is_some_and(|p|p.ends_with("Contents/MacOS")),
            "뷰어로 사용할 응용 프로그램을 선택하세요.");
    }
    ensure!(canonical.is_file(),"뷰어로 사용할 실행 파일을 선택하세요.");
    #[cfg(windows)]
    ensure!(canonical.extension().is_some_and(|ext|ext.eq_ignore_ascii_case("exe")),
        "뷰어로 사용할 실행 파일을 선택하세요.");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        ensure!(canonical.metadata()?.permissions().mode() & 0o111!=0,"실행 권한이 있는 뷰어를 선택하세요.");
    }
    Ok(Some(Program::Binary(canonical)))
}

pub(crate) fn validate(path:&Path)->Result<String> {
    ensure!(program(path)?.is_some(),"북매니저는 비워 두면 내장 뷰어로 열립니다.");
    let value=path.to_str().context("프로그램 경로의 문자를 확인하세요.")?;
    ensure!(value==value.trim() && value.len()<=32768 && !value.chars().any(char::is_control),
        "프로그램 경로의 문자를 확인하세요.");
    Ok(value.to_owned())
}

impl Program {
    fn command(&self,book:&Path)->Command {
        let mut command=match self {
            Self::Binary(program)=>Command::new(program),
            #[cfg(target_os="macos")]
            Self::Bundle(path)=>{
                let mut open=Command::new("/usr/bin/open");
                open.arg("-a").arg(path);
                open
            }
        };
        command.arg(book).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        command
    }

    fn run(&self,book:&Path)->io::Result<bool>{
        let mut child=self.command(book).spawn()?;
        #[cfg(target_os="macos")]
        if matches!(self,Self::Bundle(_)) {return Ok(child.wait()?.success());}
        // Do not hold a GPUI worker until the user quits a standalone viewer.
        std::thread::Builder::new().name("viewer-wait".into()).spawn(move||{let _=child.wait();})?;
        Ok(true)
    }
}

pub(crate) fn book_path(path:&Path)->Result<PathBuf>{
    let (book,metadata)=leaf::book_file::locate(path).context("책 파일을 찾을 수 없습니다. 저장 위치를 확인하세요.")?;
    ensure!(book.is_absolute() && metadata.is_file() && crate::reader::kind(&book).is_some(),"열 수 있는 책 파일을 선택하세요.");
    fs::File::open(&book).context("책을 읽을 수 없습니다. 파일 권한을 확인하세요.")?;
    Ok(book)
}

// A self-reference can come from an older installation. Route it back to
// the built-in reader before trying to spawn anything.
pub(crate) fn open(viewer:&Path,path:&Path,simulate:bool)->Result<Option<PathBuf>>{
    let Some(program)=program(viewer)? else {return Ok(None);};
    let book=book_path(path)?;
    if !simulate {
        ensure!(program.run(&book).context("외부 뷰어를 실행할 수 없습니다.")?,"외부 뷰어가 책을 열지 못했습니다.");
    }
    Ok(Some(book))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_opens_its_own_program_or_interprets_a_filename_as_options()->Result<()> {
        let root=tempfile::tempdir()?;
        let book=root.path().join("-n $(test) 'one' & two.PDF");
        fs::write(&book,b"%PDF")?;
        let current=std::env::current_exe()?;
        assert!(validate(&current).is_err());
        assert_eq!(open(&current,&book,true)?,None);
        assert!(validate(Path::new("relative")).is_err());
        assert!(validate(&root.path().join("missing")).is_err());
        assert!(validate(&book).is_err());
        assert!(book_path(&root.path().join("gone.pdf")).is_err());
        let command=Program::Binary(current).command(&book);
        assert_eq!(command.get_args().collect::<Vec<_>>(),[book.as_os_str()]);
        assert_eq!(book_path(&book)?,book);
        Ok(())
    }

    #[cfg(target_os="macos")]
    #[test]
    fn bundle_opens_the_requested_book_with_a_specific_application()->Result<()> {
        let root=tempfile::tempdir()?;
        let viewer=root.path().join("Book Reader.app");
        fs::create_dir_all(viewer.join("Contents/MacOS"))?;
        fs::write(viewer.join("Contents/Info.plist"),b"test")?;
        let path=root.path().join("One Classic.cbz");
        fs::write(&path,[])?;
        let command=program(&viewer)?.unwrap().command(&path);
        assert_eq!(command.get_program(),"/usr/bin/open");
        assert_eq!(command.get_args().collect::<Vec<_>>(),
            [std::ffi::OsStr::new("-a"),viewer.canonicalize()?.as_os_str(),path.as_os_str()]);
        assert_eq!(open(&viewer,&path,true)?,Some(path));
        Ok(())
    }
}
