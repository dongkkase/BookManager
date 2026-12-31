//! Compare two renderers on the same machine, with the same fonts and sample books.
use super::*;

#[test]
#[ignore = "requires a desktop session"]
fn audiobook_player_fades_buttons_and_positions_flags_above_the_focused_track() {
    let home = tempfile::tempdir().unwrap();
    let (books, manifest) = audiobook_fixture(home.path());
    let pictures = home.path().join("pictures");
    fs::create_dir(&pictures).unwrap();
    let flags = ["--folder", books.to_str().unwrap(), "--reader-check", manifest.to_str().unwrap()];
    let mut app = App::launch_configured(home.path(), &flags, |cmd| {
        cmd.env("BM_GPUI_PICTURES", &pictures);
    });
    app.operation("");
    app.operation("sample-wav");
    let state = app.operation("audio-motion-full");
    let rect = |name: &str| -> [f64; 4] { serde_json::from_value(state[name].clone()).unwrap() };
    let pixel = |name: &str, x: f64, y: f64| {
        let pixels = image::open(pictures.join(format!("audio-{name}.png"))).unwrap().into_rgb8();
        let scale = f64::from(pixels.width()) / 1120.;
        pixels.get_pixel((x * scale) as u32, (y * scale) as u32).0
    };
    let [x, y, _, h] = rect("toggleRect");
    let button = |name| pixel(name, x + 9., y + h / 2.);
    let normal = button("motion-full");
    app.operation("audio-over-toggle");
    assert_eq!(app.operation("audio-still-player")["motion"], false);
    let over = button("still-player");
    assert!(over[2] + 14 < normal[2]);
    assert!((over[2]..=normal[2]).contains(&button("over-toggle")[2]));
    app.operation("audio-over-none");
    app.operation("audio-still-off");
    assert_eq!(button("still-off"), normal);
    app.operation("audio-motion-reduced");
    assert_eq!(app.operation("audio-over-toggle")["motion"], false);
    app.operation("audio-reduced-player");
    assert_eq!(button("reduced-player"), over);
    app.operation("audio-over-none");
    let [x, y, width, height] = rect("seekRect");
    let middle = y + height / 2.;
    let flag = x + 7. + (width - 14.) / 4.;
    app.operation("audio-ms-22500");
    app.operation("audio-key-b");
    assert_eq!(app.operation("audio-click-position")["position"], 45.);
    assert_eq!(app.operation("audio-focused")["field"], "position");
    assert_eq!(pixel("focused", flag, middle - 15.), normal);
    assert_eq!(pixel("focused", x + 48., middle - 7.), normal);
    assert_ne!(pixel("motion-full", x + 48., middle - 7.), normal);
    app.operation("audio-close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[test]
#[ignore = "requires a desktop session"]
fn audiobook_dialogs_blur_the_toolbar_without_tinting_the_background() {
    let home = tempfile::tempdir().unwrap();
    let (books, manifest) = audiobook_fixture(home.path());
    let pictures = home.path().join("pictures");
    fs::create_dir(&pictures).unwrap();
    let flags = ["--folder", books.to_str().unwrap(), "--reader-check", manifest.to_str().unwrap()];
    let mut app = App::launch_configured(home.path(), &flags, |cmd| {
        cmd.env("BM_GPUI_PICTURES", &pictures);
    });
    assert_eq!(app.operation("")["stage"], "dashboard");
    app.operation("sample-wav");
    let toolbar = |name: &str| {
        let pixels = image::open(pictures.join(format!("audio-{name}.png"))).unwrap().into_rgb8();
        let at = |point: u32| (point * pixels.width() + 560) / 1120;
        let blank = pixels.get_pixel(at(200), at(57)).0;
        // Compare the darkest parts of the heading with the adjacent white area.
        let ink = (at(48)..at(69)).map(|y| {
            (at(22)..at(112)).map(|x| pixels.get_pixel(x, y)[0]).min().unwrap()
        }).min().unwrap();
        (blank, ink)
    };
    app.operation("audio-status");
    let (white, clear) = toolbar("status");
    assert!(clear < 90 && white.iter().all(|&c| c > 240));
    for (name, trigger) in [("settings", "settings"), ("list", "playlist"), ("marks", "bookmarks"), ("info", "info")] {
        assert_eq!(app.operation(&format!("audio-{name}"))["field"], "close-sheet");
        let (background, blurred) = toolbar(name);
        assert!(background.into_iter().zip(white).all(|(x, y)| x.abs_diff(y) < 4), "{name}: {background:?}");
        assert!((110..240).contains(&blurred), "{name}: {blurred}");
        assert_eq!(app.operation("audio-ui-escape")["field"], trigger);
    }
    app.operation("audio-close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[test]
#[ignore = "requires a desktop session"]
fn recommendation_wall_blurs_the_edges_but_keeps_the_center_clear() {
    for cpu in [false, true] {
        let home = tempfile::tempdir().unwrap();
        let pictures = home.path().join("pictures");
        fs::create_dir(&pictures).unwrap();
        let launch = sample_books_with(home.path(), |cmd| {
            cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720").env("BM_GPUI_PICTURES", &pictures)
                .env("BM_QA_CPU", if cpu { "1" } else { "0" });
        });
        let mut app = launch();
        app.operation("");
        app.operation("root");
        app.operation("organize-daily");
        app.operation("organize-daily-stage-wall");
        app.operation("organize-daily-stage-unfiltered");
        app.operation("organize-daily-stage-wall");
        let capture = |stage: &str| image::open(pictures.join(format!("organize-daily-stage-{stage}.png"))).unwrap().into_luma8();
        let source = capture("unfiltered");
        let blurred = capture("wall");
        let (width, height) = source.dimensions();
        assert_eq!(blurred.dimensions(), (width, height));
        let mut center = 0u64;
        let mut edges = [0u64; 2];
        for y in height / 4..height * 3 / 4 {
            for x in width / 3..width * 2 / 3 {
                center += u64::from(source.get_pixel(x, y)[0].abs_diff(blurred.get_pixel(x, y)[0]));
            }
        }
        for y in height / 8..height * 7 / 8 {
            for x in 1..width / 12 {
                for (i, frame) in [&source, &blurred].into_iter().enumerate() {
                    edges[i] += u64::from(frame.get_pixel(x, y)[0].abs_diff(frame.get_pixel(x - 1, y)[0]));
                }
            }
        }
        assert!(center < u64::from(width * height / 100), "cpu={cpu} center={center} edges={edges:?}");
        assert!(edges[1] < edges[0] * 9 / 10, "cpu={cpu} edges={edges:?}");
        app.operation("organize-keys-escape");
        writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
        app.finished();
    }
}

#[test]
#[ignore = "requires a desktop session"]
fn daily_jacket_turns_inside_a_fixed_target_for_pointer_and_keyboard() {
    let home = tempfile::tempdir().unwrap();
    let pictures = home.path().join("pictures");
    fs::create_dir(&pictures).unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720").env("BM_GPUI_PICTURES", &pictures);
    });
    let mut app = launch();
    app.operation("");
    app.operation("root");
    app.operation("organize-daily");
    let jacket = |app: &mut App, op: &str| app.operation(&format!("organize-daily-jacket-{op}"))["jacket"].clone();
    let text = jacket(&mut app, "text");
    assert!(text["frame"].is_string());
    assert_eq!(jacket(&mut app, "rest"), text);
    let over = jacket(&mut app, "hover");
    assert_eq!(over["hover"], true);
    assert_ne!(over["frame"], text["frame"]);
    let photo = jacket(&mut app, "photo");
    let bounds = &photo["bounds"];
    assert_eq!(bounds, &over["bounds"]);
    let [x, y, width, height]: [f32; 4] = serde_json::from_value(bounds.clone()).unwrap();
    let measure = |stage: &str| {
        let image = image::open(pictures.join(format!("{stage}.png"))).unwrap().into_rgb8();
        let scale = image.width() as f32 / 1280.;
        [0.16, 0.84].map(|frac| {
            let px = ((x + width * frac) * scale) as u32;
            let range = ((y - 7.) * scale) as u32..((y + height + 7.) * scale) as u32;
            range.filter(|&py| {
                let [r, g, b] = image.get_pixel(px, py).0;
                r < 70 && g < 110 && b > 146
            }).count() as f32 / scale
        })
    };
    let [left, right] = measure("organize-daily-jacket-photo");
    assert!(right > left + 1. && left > height * 0.95, "{left}, {right}, {bounds}");
    assert_eq!(&jacket(&mut app, "hover")["bounds"], bounds);
    let flat = measure("organize-daily-jacket-hover");
    assert!(flat.iter().all(|h| (h - height * 1.035).abs() < 2.), "{flat:?} {height}");
    jacket(&mut app, "rest");
    let focus = app.operation("organize-keys-focus-rec-book");
    assert_eq!(focus["controls"]["control"], "rec-book");
    assert_eq!(&focus["jacket"]["bounds"], bounds);
    assert_eq!(measure("organize-keys-focus-rec-book"), flat);
    let reduced = jacket(&mut app, "reduced");
    assert!(reduced["frame"].is_null());
    assert_eq!(&reduced["bounds"], bounds);
    let rest = measure("organize-daily-jacket-reduced");
    assert!(rest.iter().all(|h| (h - height).abs() < 2.), "{rest:?} {height}");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[test]
#[ignore = "requires a desktop session"]
fn caption_stays_centered_and_updates_with_the_workspace_palette() {
    let home = tempfile::tempdir().unwrap();
    let pictures = home.path().join("pictures");
    fs::create_dir(&pictures).unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720").env("BM_GPUI_PICTURES", &pictures);
    });
    let mut app = launch();
    let mut capture = |command: &str| {
        let status = app.operation(command);
        assert_eq!(status["viewport"], json!([1280., 720.]));
        assert_eq!(status["surface"], json!([1280., 752.]));
        let stage = status["stage"].as_str().unwrap();
        let pixels = image::open(pictures.join(format!("{stage}.png"))).unwrap().into_rgb8();
        let scale = pixels.width() as f32 / 1280.;
        assert_eq!(pixels.height(), (752. * scale).round() as u32);
        let color = *pixels.get_pixel(pixels.width() / 4, (16. * scale) as u32);
        let mut text = (pixels.width() / 4 .. 3 * pixels.width() / 4).filter(|&x| {
            (1..(30. * scale) as u32).any(|y| {
                pixels.get_pixel(x, y).0.into_iter().zip(color.0).any(|(a, b)| a.abs_diff(b) > 24)
            })
        });
        let first = text.next().expect("caption text");
        let last = text.next_back().expect("caption width");
        assert!(last - first > (48. * scale) as u32);
        assert!((first + last + 1).abs_diff(pixels.width()) <= (4. * scale) as u32, "{stage}");
        color
    };
    let light = capture("");
    assert_eq!(capture("appearance-open"), light);
    let accent = capture("appearance-key-left");
    assert_ne!(accent, light);
    assert_eq!(capture("appearance-key-escape"), accent);
    let dark = capture("appearance-switch");
    assert!(accent[1].saturating_sub(dark[1]) > 100);
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[test]
#[ignore = "requires a desktop session"]
fn viewer_controls_keep_their_size_when_the_workspace_font_scale_changes() {
    let home = tempfile::tempdir().unwrap();
    let pictures = home.path().join("pictures");
    fs::create_dir(&pictures).unwrap();
    let mut app = launch_reader_samples_with(&home, "bm-test-40-sheets.cbz", 40, |cmd| {
        cmd.env("BM_READER_PICTURES", &pictures).env("TMPDIR", home.path().canonicalize().unwrap());
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
    });
    app.operation("");
    assert_eq!(app.operation("appearance-english-default")["appearance"]["scale"], 100);
    app.operation("sample-cbz");
    let original = app.operation("settings");
    assert_eq!(original["settings"], true);
    let capture = |app: &mut App, name: &str| {
        assert_eq!(app.operation(name)["saved"], true);
        image::open(pictures.join(format!("{name}.png"))).unwrap().into_rgb8()
    };
    let before = capture(&mut app, "snapshot-normal");
    assert_eq!(app.operation("appearance-english")["appearance"]["scale"], 155);
    let current = app.operation("status");
    assert_eq!(current["chrome"]["language"], 1);
    assert_eq!(current["settings"], true);
    assert_eq!(current["textStyle"], original["textStyle"]);
    let after = capture(&mut app, "snapshot-scaled");
    assert_eq!(before.dimensions(), after.dimensions());
    let width = (320. * f64::from(before.width()) / current["viewport"][0].as_f64().unwrap()) as u32;
    let left = before.width() - width;
    let rows = before.enumerate_rows().zip(after.enumerate_rows());
    let changes: usize = rows.map(|((_, a), (_, b))| {
        a.zip(b).filter(|((x, _, p), (_, _, q))| *x >= left && p != q).count()
    }).sum();
    assert!(changes < (width * before.height() / 1000) as usize, "{changes} changed pixels");
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

fn rendered_books(home: &Path) -> (std::path::PathBuf, std::path::PathBuf) {
    let books=home.canonicalize().unwrap().join("books");
    fs::create_dir(&books).unwrap();
    let pdf=books.join("01 Coast.pdf");
    let epub=books.join("02 바다를 걷는 시간.epub");
    fs::write(&pdf,include_bytes!("../../examples/books/01 Coast.pdf")).unwrap();
    fs::write(&epub,include_bytes!("../../examples/books/02 바다를 걷는 시간.epub")).unwrap();
    let manifest=home.join("test.json");
    fs::write(&manifest,json!({"pdf":pdf,"epub":epub}).to_string()).unwrap();
    (books, manifest)
}

#[test]
#[ignore = "requires a desktop session"]
fn viewer_settings_keeps_the_focus_outline_inside_each_segment() {
    let home = tempfile::tempdir().unwrap();
    let pictures = home.path().join("pictures");
    fs::create_dir(&pictures).unwrap();
    let (books, manifest) = rendered_books(home.path());
    let flags = ["--folder", books.to_str().unwrap(), "--reader-check", manifest.to_str().unwrap()];
    let mut app = App::launch_configured(home.path(), &flags, |cmd| {
        cmd.env("BM_READER_PICTURES", &pictures);
    });
    app.operation("");
    let book = app.operation("epub");
    assert_eq!(book["viewport"], json!([1280., 900.]));
    app.operation("settings");
    app.operation("viewer-focus-dismiss");
    let mut check = |op: &str, i: u32| {
        let state = app.operation(op);
        assert_eq!(state["activeControl"], "setting-mode");
        assert_eq!(state["controlIndex"], i);
        let name = format!("snapshot-mode-{op}-{i}");
        assert_eq!(app.operation(&name)["saved"], true);
        let image = image::open(pictures.join(format!("{name}.png"))).unwrap().into_rgb8();
        let scale = image.width() as f32 / 1280.;
        let blue = |x: f32, y: f32| {
            let [r, _, b] = image.get_pixel((x * scale) as u32, ((32. + y) * scale) as u32).0;
            b.saturating_sub(r) > 100
        };
        let y = state["controlY"].as_f64().unwrap() as f32;
        for j in 0..4 {
            let x = 958. + j as f32 * 74.;
            for (dx, dy) in [(2., 0.), (71., 0.), (36., -20.), (36., 20.)] {
                assert_eq!(blue(x + dx, y + dy), i == j, "button {i}, segment {j}, ({dx}, {dy})");
            }
        }
    };
    check("viewer-key-tab", 0);
    check("viewer-key-tab", 1);
    check("viewer-key-tab", 2);
    check("viewer-key-shift-tab", 1);
    let selected = app.operation("viewer-key-enter");
    assert_eq!(selected["prefs"]["mode"], book["prefs"]["mode"]);
    assert_eq!(selected["page"], book["page"]);
    app.operation("viewer-key-escape");
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[test]
#[ignore = "requires a desktop session"]
fn viewer_help_hover_distinguishes_selected_tabs_and_respects_reduced_motion() {
    let home = tempfile::tempdir().unwrap();
    let pictures = home.path().join("pictures");
    fs::create_dir(&pictures).unwrap();
    let mut app = launch_reader_samples_with(&home, "bm-test-40-sheets.cbz", 40, |cmd| {
        cmd.env("BM_READER_PICTURES", &pictures).env("TMPDIR", home.path().canonicalize().unwrap());
    });
    app.operation("");
    let book = app.operation("sample-cbz");
    assert_eq!(book["viewport"], json!([1280., 900.]));
    for mode in ["full-motion", "reduce"] {
        app.operation(mode);
        app.operation("viewer-over-none");
        app.operation("help");
        let mut capture = |over: &str| {
            let state = app.operation(&format!("viewer-over-{over}"));
            assert_eq!(state["help"], 0);
            assert_eq!(state["page"], book["page"]);
            let name = format!("snapshot-{mode}-{over}");
            assert_eq!(app.operation(&name)["saved"], true);
            image::open(pictures.join(format!("{name}.png"))).unwrap().into_rgb8()
        };
        let original = capture("none");
        let close = capture("dismiss");
        let active = capture("help-active");
        let other = capture("help-other");
        let scale = original.width() as f32 / 1280.;
        let pixel = |img: &image::RgbImage, x: f32, y: f32| {
            *img.get_pixel((x * scale) as u32, ((y + 32.) * scale) as u32)
        };
        // Both tabs receive the same hover treatment. The selected tab must
        // regain its accent once the pointer moves to a different topic.
        let tint = pixel(&original, 258., 163.);
        let hover = pixel(&active, 258., 163.);
        assert_ne!(hover, tint);
        assert_eq!(pixel(&other, 258., 163.), tint);
        assert_eq!(pixel(&other, 315., 163.), hover);
        // The panel is centered at 84% of the viewport height. Measure its
        // circular close button below the pointer so the tooltip cannot overlap.
        let edge = |img: &image::RgbImage| {
            let x = (1002. * scale) as u32;
            let bg = pixel(img, 1002., 134.);
            ((141. * scale) as u32 .. (164. * scale) as u32)
                .rfind(|&y| *img.get_pixel(x, y) != bg).unwrap()
        };
        assert_ne!(pixel(&close, 1002., 119.), pixel(&original, 1002., 119.));
        let lift = edge(&original) as i32 - edge(&close) as i32;
        if mode == "reduce" { assert_eq!(lift, 0); }
        else { assert!((lift as f32 - scale).abs() < 1., "close button moved {lift}px"); }
        app.operation("help-close");
    }
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

#[test]
#[ignore = "requires a desktop session"]
fn immersive_fade_blends_the_exposed_edge_and_keeps_the_overlap_bright() {
    let home = tempfile::tempdir().unwrap();
    let pictures = home.path().join("pictures");
    fs::create_dir(&pictures).unwrap();
    let mut app = launch_reader_samples_with(&home, "bm-test-40-sheets.cbz", 40, |cmd| {
        cmd.env("BM_READER_PICTURES", &pictures).env("TMPDIR", home.path().canonicalize().unwrap());
    });
    app.operation("");
    app.operation("sample-cbz");
    app.operation("full-motion");
    app.operation("turn-fade");
    let page = app.operation("immersive");
    let left = page["page"]["rect"]["x"].as_f64().unwrap();
    let capture = |app: &mut App, name: &str| {
        assert_eq!(app.operation(name)["saved"], true);
        image::open(pictures.join(format!("{name}.png"))).unwrap().into_rgb8()
    };
    let before = capture(&mut app, "snapshot-before");
    assert_eq!(app.operation("hold-fade")["held"], true);
    let half = capture(&mut app, "snapshot-half");
    let delta = |x: u32| {
        let y = before.height() / 2;
        let a = before.get_pixel(x, y).0;
        let b = half.get_pixel(x, y).0;
        a.into_iter().zip(b).map(|(c, d)| u32::from(c.abs_diff(d))).sum::<u32>()
    };
    // The test comic changes aspect ratio on each page but has a uniform color.
    let scale = f64::from(before.width()) / page["viewport"][0].as_f64().unwrap();
    assert!(delta(before.width() / 2) <= 4);
    assert!(delta(((left + 20.) * scale) as u32) > 4);
    assert_eq!(app.operation("undo-drag")["held"], false);
    assert_eq!(app.operation("status")["saved"], 0);
    app.operation("reduce");
    assert_eq!(app.operation("next")["saved"], 1);
    let after = capture(&mut app, "snapshot-after");
    // The two glows must not both paint at full intensity in the open gutter.
    let gutter = ((left - 40.) * scale) as u32;
    let brightness = |frame: &image::RgbImage| {
        frame.get_pixel(gutter, frame.height() / 2).0.into_iter().map(u32::from).sum::<u32>()
    };
    assert!(brightness(&half) <= brightness(&before).max(brightness(&after)) + 12);
    app.operation("close");
    writeln!(app.0.stdin.as_mut().unwrap(), "quit").unwrap();
    app.finished();
}

fn capture(home:&Path,cpu:bool) {
    let pictures=home.join("pictures");
    let launch=|flags:&[&str]|App::launch_configured(home,flags,|command|{
        command.env("BM_QA_CPU",if cpu {"1"}else{"0"}).env("BM_READER_PICTURES",&pictures);
    });
    let mut app=launch(&["--snapshots",pictures.to_str().unwrap(),"--compact"]);
    while app.line()!="DONE" {}
    app.finished();
    let (books, manifest) = rendered_books(home);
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
            if !cpu {
                cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "720");
            }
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
        let caption = 32;
        let left = (width - 1090) / 2;
        let top = caption + ((height - caption) as f32 * 0.11).round().min(112.) as u32;
        let edges = |img: &image::RgbImage, left: u32, right: u32, top: u32, bottom: u32| -> usize {
            (top..bottom).map(|y| (left..right).filter(|&x| {
                img.get_pixel(x, y)[1].abs_diff(img.get_pixel(x + 1, y)[1]) > 28
            }).count()).sum()
        };
        let initial = edges(&before, 6, left - 12, caption + 8, height - 8);
        let blurred = edges(&dialog, 6, left - 12, caption + 8, height - 8);
        let sharp = edges(&dialog, left + 34, left + 540, top + 190, top + 405);
        assert!((1..caption - 1).all(|y| (width / 2 - 75..width / 2 + 75)
            .all(|x| before.get_pixel(x, y) == dialog.get_pixel(x, y))),
            "the dialog must leave the title bar sharp, cpu={cpu}");
        assert!(initial > 120 && blurred * 6 < initial && sharp > 100,
            "cpu={cpu}, before={initial}, filtered={blurred}, foreground={sharp}");
        let color = |image: &image::RgbImage, x, y| image.get_pixel(left + x, top + y).0;
        assert!(color(&dialog, 302, 45).iter().all(|&v| v > 242));
        assert!(color(&dialog, 2, 2)[1] < 229);
        let gutter = if cpu { 0 } else { 10 };
        let edge = 1090 - 24 - gutter;
        assert!((edge - 1..=edge + 1).any(|x| color(&dialog, x, 94)[0] < 234),
            "help cards must leave room for a visible scrollbar");
        if !cpu {
            assert_eq!((width, height), (1280, 720 + caption));
            let covered = (164..232).filter(|&x| dialog.get_pixel(x, height - 100)[1] < 64).count();
            assert!(covered < 24, "the sidebar tooltip must not cover the FAQ after opening");
        }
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
fn enlarged_help_preserves_spaces_in_selections_across_soft_wraps() {
    let home = tempfile::tempdir().unwrap();
    let launch = sample_books_with(home.path(), |cmd| {
        cmd.env("BM_WIDTH", "1280").env("BM_HEIGHT", "722");
    });
    for (language, text) in [
        ("english", "Add a folder under Library settings, then apply. The list updates while your files stay where they are."),
        ("japanese", "設定のライブラリで本の入ったフォルダを追加し、適用します。元の場所を変えずに一覧へ登録します。"),
    ] {
        let mut app = launch();
        app.operation("");
        app.operation("all");
        app.operation(&format!("appearance-{language}"));
        let mut guide = |op: &str| app.operation(&format!("organize-keys-{op}"))["work"]["guide"].clone();
        let open = guide("help-click");
        // The one-line support bar reserves the same horizontal scrollbar as the desktop guide.
        assert_eq!(open["height"], 540., "{open}");
        assert_eq!(open["limit"], 184., "{open}");
        assert!(open["supportWidth"].as_f64().unwrap() > 0., "{open}");
        guide("help-wrapped-start");
        let selected = guide("help-wrapped-drag");
        assert_eq!(selected["selectedChars"], text.chars().count(), "{language} {selected}");
        assert_eq!(guide("ctrl-c")["selectedChars"], selected["selectedChars"]);
        assert_eq!(guide("escape")["dialog"], false);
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
    assert_eq!(guide("help-click")["highlight"], "Close");
    let last_link = app.operation("organize-keys-shift-tab");
    assert_eq!(last_link["work"]["guide"]["highlight"], "Link(5)");
    assert_eq!(last_link["controls"]["hint"], true);
    assert_eq!(app.operation("organize-keys-up")["controls"]["hint"], false);
    assert_eq!(app.operation("organize-keys-shift-tab")["controls"]["hint"], true);
    assert_eq!(app.operation("organize-keys-escape")["work"]["guide"]["dialog"], false);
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
    assert_eq!(app.operation("organize-keys-tab")["controls"]["control"], "command-close");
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
