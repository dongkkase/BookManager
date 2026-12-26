//! Compare two renderers on the same machine, with the same fonts and sample books.
use super::*;

fn capture(home:&Path,cpu:bool) {
    let pictures=home.join("pictures");
    let launch=|flags:&[&str]|App::launch_configured(home,flags,|command|{
        command.env("BM_QA_CPU",if cpu {"1"}else{"0"}).env("BM_READER_PICTURES",&pictures);
    });
    let mut app=launch(&["--snapshots",pictures.to_str().unwrap(),"--compact"]);
    while app.line()!="DONE" {}
    app.finished();
    let books=home.canonicalize().unwrap().join("books");
    fs::create_dir(&books).unwrap();
    let pdf=books.join("01 Coast.pdf");
    let epub=books.join("02 바다를 걷는 시간.epub");
    fs::write(&pdf,include_bytes!("../../examples/books/01 Coast.pdf")).unwrap();
    fs::write(&epub,include_bytes!("../../examples/books/02 바다를 걷는 시간.epub")).unwrap();
    let manifest=home.join("test.json");
    fs::write(&manifest,json!({"pdf":pdf,"epub":epub}).to_string()).unwrap();
    let mut app=launch(&["--folder",books.to_str().unwrap(),"--reader-check",manifest.to_str().unwrap()]);
    assert_eq!(app.operation("")["stage"],"dashboard");
    for op in ["epub","snapshot-epub","spread","snapshot-epub-spread","pdf","snapshot-pdf",
        "spread","turn-page","hold-upper","snapshot-held","undo-drag",
        "zoom-pointer","zoom-pointer","zoom-pointer","hold-lower","snapshot-zoomed","undo-drag","close"] {
        let result=app.operation(op);
        if op.starts_with("snapshot-") {assert_eq!(result["saved"],true,"{op}");}
        if op=="hold-upper" {
            let id=result["turnFrame"].as_u64().unwrap();
            assert_eq!(app.operation("hold-upper")["turnFrame"],id);
            assert_ne!(app.operation("hold-lower")["turnFrame"],id);
            let again=app.operation("hold-upper")["turnFrame"].as_u64().unwrap();
            assert_ne!(again,id);
            let near=app.operation("hold-near")["turnFrame"].as_u64().unwrap();
            let flat=app.operation("hold-flat")["turnFrame"].as_u64().unwrap();
            assert_ne!(near,flat);
            let end=app.operation("hold-end");
            assert_eq!(end["turnFrame"],flat);
            assert_eq!(end["held"],true);
            assert_eq!(end["saved"],result["saved"]);
            assert_ne!(app.operation("hold-near")["turnFrame"],flat);
            let upper=app.operation("hold-upper")["turnFrame"].as_u64().unwrap();
            assert_ne!(upper,again);
            assert_eq!(app.operation("hold-upper")["turnFrame"],upper);
        } else if op=="undo-drag" {
            assert!(result["turnFrame"].is_null());
        }
    }
    writeln!(app.0.stdin.as_mut().unwrap(),"quit").unwrap();
    app.finished();
}

#[test]
#[ignore = "requires a desktop session"]
fn cpu_drawing_matches_the_gpu_on_cropped_covers_text_and_folded_pages() {
    let gpu=tempfile::tempdir().unwrap();
    let cpu=tempfile::tempdir().unwrap();
    capture(gpu.path(),false);
    capture(cpu.path(),true);
    for name in ["home","folder","child","all","select","table","tile","grid","dark","search","right",
        "snapshot-epub","snapshot-epub-spread","snapshot-pdf","snapshot-held","snapshot-zoomed"] {
        let read=|p:&Path|image::open(p.join("pictures").join(format!("{name}.png"))).unwrap().into_rgb8();
        let (a,b)=(read(gpu.path()),read(cpu.path()));
        assert_eq!(a.dimensions(),b.dimensions(),"{name}");
        let mut error=0u64;
        let mut changed=0usize;
        for (x,y) in a.pixels().zip(b.pixels()) {
            let differences=std::array::from_fn::<_,3,_>(|i|x[i].abs_diff(y[i]));
            error+=differences.iter().map(|n|u64::from(*n)).sum::<u64>();
            changed+=usize::from(differences.iter().any(|n|*n>32));
        }
        let mean=error as f64/a.as_raw().len() as f64;
        let ratio=changed as f64/(a.width()*a.height()) as f64;
        eprintln!("{name} mean error {mean:.4}, difference above 32 in {:.3}% of pixels",ratio*100.);
        assert!(mean<1. && ratio<0.01,"{name}");
    }
}
