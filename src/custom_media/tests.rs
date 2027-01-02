use super::*;
use serde_json::json;

const GIF: &[u8] = include_bytes!("../../assets/working.gif");
const WAV: &[u8] = include_bytes!("../../assets/comic-click.wav");

#[test]
fn uploads_keep_originals_separate_from_drafts_and_survive_reopening() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let original = root.join("내 그림.GIF");
    fs::write(&original, GIF).unwrap();
    let mut first = Upload::prepare(Kind::Image, root, &original, || true).unwrap();
    let second = Upload::prepare(Kind::Image, root, &original, || true).unwrap();
    assert_ne!(first.file, second.file);
    let mut files = Collection::default();
    files.push(first.item.clone());
    files.push(second.item.clone());
    assert_eq!(files.items[0].name, "내 그림.GIF");
    assert_eq!(files.items[1].name, "내 그림 (2).GIF");
    assert_eq!(files.index(), Some(1));
    let discarded = second.file.path().unwrap();
    drop(second);
    assert!(!discarded.exists());
    first.commit();
    let saved = first.file.clone();
    drop(first);
    fs::write(&original, b"replacement").unwrap();
    assert_eq!(saved.read().unwrap(), GIF);
    saved.remove().unwrap();
    assert_eq!(fs::read(&original).unwrap(), b"replacement");
    assert_eq!(fs::read_dir(root.join("loading-images")).unwrap().count(), 0);
}

#[test]
fn invalid_wrong_kind_and_oversized_files_leave_no_copies() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let bad = root.join("empty.wav");
    for data in [b"".as_slice(), b"unplayable", GIF] {
        fs::write(&bad, data).unwrap();
        assert!(Upload::prepare(Kind::Sound, root, &bad, || true).is_err());
    }
    let mislabeled = root.join("fake.gif");
    fs::write(&mislabeled, WAV).unwrap();
    assert!(Upload::prepare(Kind::Image, root, &mislabeled, || true).is_err());
    assert!(Upload::prepare(Kind::Sound, root, &mislabeled, || true).is_err());
    File::create(&bad).unwrap().set_len(MAX_BYTES + 1).unwrap();
    assert!(Upload::prepare(Kind::Sound, root, &bad, || true).is_err());
    assert!(!root.join("notification-sounds").exists() && !root.join("loading-images").exists());
}

#[test]
fn settings_cannot_supply_paths_or_cross_media_types() {
    let id = "99be81a843f34555a3c938527d98111a.wav";
    let files = json!({"items":[
        {"id":"../config.json","name":"file.wav"}, {"id":id,"name":"알림.wav"},
        {"id":"99be81a843f34555a3c938527d98111a.png","name":"../A.png"},
        {"id":id,"name":"중복.wav"}
    ],"selected":"../config.json","random":true});
    let sounds = Collection::read(&files, Kind::Sound);
    assert_eq!(sounds.items.len(), 1);
    assert_eq!(sounds.index(), None);
    assert_eq!(sounds.choose(false, None), Some(0));
    assert!(Collection::read(&files, Kind::Image).items.is_empty());
    let dir = tempfile::tempdir().unwrap();
    let forged = Managed { root: dir.path().to_owned(), id: "../config.json".into(), kind: Kind::Sound };
    assert!(forged.read().is_err() && forged.remove().is_err());
}

#[cfg(unix)]
#[test]
fn linked_storage_does_not_follow_other_directories_or_files() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let source = root.join("outside.wav");
    fs::write(&source, WAV).unwrap();
    let target = root.join("notification-sounds");
    symlink(root, &target).unwrap();
    assert!(Upload::prepare(Kind::Sound, root, &source, || true).is_err());
    fs::remove_file(&target).unwrap();
    let upload = Upload::prepare(Kind::Sound, root, &source, || true).unwrap();
    let path = upload.file.path().unwrap();
    fs::remove_file(&path).unwrap();
    symlink(&source, &path).unwrap();
    assert!(upload.file.read().is_err() && upload.file.remove().is_err());
    drop(upload);
    assert!(path.is_symlink());
    assert_eq!(fs::read(source).unwrap(), WAV);
}

#[test]
fn random_picks_only_uploads_and_never_changes_the_explicit_selection() {
    let mut group = Collection { random: true, ..Default::default() };
    assert_eq!(group.choose(false, None), None);
    for i in 0..3 {
        group.push(Item { id: format!("{i:032x}.gif"), name: format!("clip{i}.gif") });
        assert_eq!(group.choose(true, None), Some(i));
        let mut last = group.choose(false, None).unwrap();
        for _ in 0..100 {
            let next = group.choose(false, Some(last)).unwrap();
            assert!(next <= i && (i == 0 || last != next));
            last = next;
        }
        assert_eq!(group.index(), Some(i));
    }
    group.random = false;
    assert_eq!(group.choose(false, Some(2)), Some(2));
}
