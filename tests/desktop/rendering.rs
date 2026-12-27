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

#[test]
#[ignore = "requires a desktop session"]
fn help_filters_only_the_backdrop_and_returns_focus_to_the_sidebar() {
    for cpu in [false, true] {
        let home = tempfile::tempdir().unwrap();
        let pictures = home.path().join("pictures");
        fs::create_dir(&pictures).unwrap();
        let launch = sample_books_with(home.path(), |cmd| {
            cmd.env("BM_QA_CPU", if cpu { "1" } else { "0" }).env("BM_GPUI_PICTURES", &pictures);
        });
        let mut app = launch();
        app.operation("");
        app.operation("all");
        let open = app.operation("organize-keys-help-click");
        assert_eq!(open["work"]["guide"]["highlight"], "Close");
        assert_eq!(open["controls"]["keyboard"], false);
        let read = |name: &str| image::open(pictures.join(format!("{name}.png"))).unwrap().into_rgb8();
        let before = read("all");
        let dialog = read("organize-keys-help-click");
        assert_eq!(before.dimensions(), dialog.dimensions());
        let (width, height) = dialog.dimensions();
        let (left, top) = ((width - 1090) / 2, (height as f32 * 0.11).round().min(112.) as u32);
        let edges = |img: &image::RgbImage, left: u32, right: u32, top: u32, bottom: u32| -> usize {
            (top..bottom).map(|y| (left..right).filter(|&x| {
                img.get_pixel(x, y)[1].abs_diff(img.get_pixel(x + 1, y)[1]) > 28
            }).count()).sum()
        };
        let initial = edges(&before, 6, left - 12, 8, height - 8);
        let blurred = edges(&dialog, 6, left - 12, 8, height - 8);
        let sharp = edges(&dialog, left + 34, left + 540, top + 190, top + 405);
        assert!(initial > 120 && blurred * 6 < initial && sharp > 100,
            "cpu={cpu}, before={initial}, filtered={blurred}, foreground={sharp}");
        let color = |image: &image::RgbImage, x, y| image.get_pixel(left + x, top + y).0;
        assert!(color(&dialog, 302, 45).iter().all(|&v| v > 242));
        assert!(color(&dialog, 2, 2)[1] < 229);
        app.operation("organize-keys-help-hover");
        let hover = read("organize-keys-help-hover");
        let blue = |image: &image::RgbImage| (22..26).any(|x| {
            let [r, _, b] = color(image, x, 96);
            b.saturating_sub(r) > 90
        });
        assert!(!blue(&dialog) && blue(&hover), "card border should respond only to hover");
        assert_eq!(app.operation("organize-keys-help-faq")["work"]["guide"]["expanded"][0], false);
        assert_eq!(app.operation("organize-keys-help-keys")["work"]["guide"]["highlight"], "Search");
        assert_eq!(app.operation("organize-keys-escape")["work"]["menu"], "None");
        app.operation("organize-keys-focus-help");
        assert_eq!(app.operation("organize-keys-enter")["work"]["menu"], "About");
        assert_eq!(app.operation("organize-keys-escape")["controls"]["control"], "help");
        app.operation("organize-keys-help-click");
        assert_eq!(app.operation("organize-keys-help-outside")["work"]["menu"], "None");
        writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
        app.finished();
    }
}

#[test]
#[ignore = "requires a desktop session"]
fn help_compact_wraps_focus_and_selects_only_the_visible_reading_area() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "808").env("BM_HEIGHT", "640");
    });
    let mut app = launch();
    app.operation("");
    app.operation("all");
    let mut guide = |op: &str| app.operation(&format!("organize-keys-{op}"))["work"]["guide"].clone();
    let opened = guide("help-click");
    assert!(opened["limit"].as_f64().unwrap() > 250., "{opened}");
    let word = guide("help-word");
    assert_eq!(word["selectedChars"], 5, "{word}");
    let paragraph = guide("help-paragraph");
    assert!(paragraph["selectedChars"].as_u64().unwrap() > 30, "{paragraph}");
    assert_eq!(guide("ctrl-c")["selectedChars"], paragraph["selectedChars"]);
    guide("help-start");
    let drag = guide("help-drag");
    assert!((6..16).contains(&drag["selectedChars"].as_u64().unwrap()), "{drag}");
    assert_eq!(guide("ctrl-a")["selectedChars"], paragraph["selectedChars"]);
    let faq = guide("help-faq");
    assert_eq!(faq["expanded"][0], false);
    assert_eq!(faq["selectedChars"], 0);
    assert!(guide("pagedown")["scroll"].as_f64().unwrap() > 220.);
    assert_eq!(guide("home")["scroll"].as_f64(), Some(0.));
    assert_eq!(guide("help-keys")["highlight"], "Search");
    assert_eq!(guide("shift-tab")["highlight"], "Close");
    assert_eq!(guide("shift-tab")["highlight"], "Results");
    let last = guide("shift-tab");
    assert_eq!(last["highlight"], "Topic(12)");
    assert!(last["topics"].as_f64().unwrap() > 0., "{last}");
    assert_eq!(guide("enter")["section"], 12);
    assert_eq!(guide("escape")["dialog"], false);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[test]
#[ignore = "requires a desktop session"]
fn command_search_wraps_and_resets_only_when_text_changes() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books(home.path());
    let mut app = launch();
    app.operation("");
    let opened = app.operation("organize-work-menu");
    let count = opened["work"]["commands"].as_array().unwrap().len();
    assert_eq!(count, 34);
    let end = app.operation("organize-keys-end");
    assert_eq!(end["work"]["commandIndex"], count - 1);
    assert!(end["work"]["commandY"].as_f64().unwrap() > 0.);
    assert_eq!(app.operation("organize-keys-down")["work"]["commandIndex"], 0);
    assert_eq!(app.operation("organize-keys-up")["work"]["commandIndex"], count - 1);
    assert_eq!(app.operation("organize-keys-home")["work"]["commandIndex"], 0);
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "close");
    assert_eq!(app.operation("organize-keys-down")["work"]["commandIndex"], 0);
    app.operation("organize-keys-shift-tab");
    assert_eq!(app.operation("organize-keys-down")["work"]["commandIndex"], 1);
    let query = app.operation("organize-work-query");
    assert_eq!(query["work"]["commandIndex"], 0);
    assert_eq!(query["work"]["commands"].as_array().unwrap().len(), 2);
    app.operation("organize-keys-down");
    assert_eq!(app.operation("organize-keys-left")["work"]["commandIndex"], 1);
    assert_eq!(app.operation("organize-work-no-command")["work"]["commands"], json!([]));
    assert_eq!(app.operation("organize-keys-enter")["work"]["menu"], "Commands");
    assert_eq!(app.operation("organize-keys-escape")["work"]["menu"], "None");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}
