use super::*;

#[test]
#[ignore = "reads the selected EPUBs into memory using the private catalog and archived reading positions"]
fn verify_archived_epub_locations() -> anyhow::Result<()> {
    use leaf::epub::{Document, Layout};
    use std::path::Path;

    let positions = super::super::legacy::epub_positions_for_audit()?;
    let mut unreadable = 0;
    let mut missing = 0;
    let mut invalid = 0;
    let mut opened = 0;
    let mut with_quote = 0;
    let mut fallback = [0;2];
    let mut located = [0;2];
    let mut quotation = [0;2];
    let mut portable = [0;2];
    let mut both = 0;
    let mut moved = [0;2];
    let layouts = [Layout::default(), Layout {
        width: 382., height: 566., pad_x: 30., pad_y: 30., ..Layout::default()
    }];
    // Never log a name, path, quotation or parser error from a private book.
    for (name,state) in &positions {
        let path = Path::new(name);
        if path.symlink_metadata().is_ok_and(|m| !m.is_file()) {
            unreadable += 1;
            continue;
        }
        let Ok(bytes) = leaf::load_book(path) else {
            if leaf::book_file::locate(path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
                missing += 1;
            }
            unreadable += 1;
            continue;
        };
        let Ok(mut doc) = Document::new(bytes, layouts[0]) else { invalid += 1; continue };
        opened += 1;
        with_quote += usize::from(state["epubPosition"]["textQuote"].is_string());
        let mut matches = 0;
        for (i,layout) in layouts.iter().enumerate() {
            if i > 0 && doc.reflow(*layout).is_err() { continue; }
            let Some(q) = resume_query(state) else { continue };
            let meta = doc.meta();
            let pos = doc.positions();
            let prior = super::super::positions::chapter(&meta,&pos,&state["epubPosition"]);
            let Some(hit) = find(&mut doc, &pos, vec![q], || false).pop() else {
                if let Some(page) = prior {
                    assert!(page < meta.locators.len());
                    fallback[i] += 1;
                }
                continue;
            };
            let page = meta.resolve(hit.loc);
            assert!(page < meta.locators.len() && meta.locators[page].0 == hit.loc.0);
            located[i] += 1;
            if !hit.matched.is_empty() {
                matches += 1;
                quotation[i] += 1;
            }
            if prior.is_some_and(|p| p != page) { moved[i] += 1; }
            if let Some(v) = super::super::positions::portable(&meta, &pos, page)
                && super::super::positions::resolve(&meta, &pos, &v) == Some(page) {
                portable[i] += 1;
            }
        }
        if matches == 2 { both += 1; }
    }
    assert_eq!(positions.len(), opened + unreadable + invalid);
    println!("EPUB states={} unreadable={unreadable} missing={missing} invalid={invalid} opened={opened} with_quote={with_quote}",positions.len());
    println!("EPUB fallback={fallback:?} located={located:?} quotes={quotation:?} both={both} portable={portable:?} other_than_page_ratio={moved:?}");
    Ok(())
}
