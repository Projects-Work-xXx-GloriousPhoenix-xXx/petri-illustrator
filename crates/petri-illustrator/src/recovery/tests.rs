//! Tests of [`super`].

use super::*;
use crate::diagram::add_place;
use eframe::egui::Pos2;

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("petri-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// A program that keeps its nets in `folder`.
fn program(folder: &Path) -> App {
    let mut app = App::default();
    app.start(false);
    app.recovery = Recovery::start(folder, true);
    app
}

/// As after the time to write has come.
fn write_now(app: &mut App) {
    if app.keep_unsaved().is_some() {
        app.recovery.due = Some(std::time::Instant::now());
        assert_eq!(app.keep_unsaved(), None);
    }
}

fn nets(folder: &Path) -> usize {
    let files = std::fs::read_dir(folder).unwrap().flatten();
    files
        .filter(|f| f.path().extension().is_some_and(|e| e == "json"))
        .count()
}

#[test]
fn a_net_left_unsaved_is_offered_by_the_next_program_only() {
    let folder = folder("left");
    let mut first = program(&folder);
    assert_eq!(first.keep_unsaved(), None);
    assert_eq!(nets(&folder), 0, "nothing to keep yet");
    add_place(&mut first.net, Pos2::ZERO);
    first.net.name = "Lost".into();
    write_now(&mut first);
    assert_eq!(nets(&folder), 1);

    // While the first one runs, its net is its own.
    let second = program(&folder);
    assert!(second.recovery.found.is_empty());
    drop(second);

    // It ends with no goodbye.
    drop(first);
    let mut third = program(&folder);
    assert_eq!(third.recovery.found.len(), 1);
    assert!(program(&folder).recovery.found.is_empty(), "taken");
    third.restore(0);
    assert_eq!(
        (third.net.name.as_str(), third.net.places.len()),
        ("Lost", 1)
    );
    assert!(third.unsaved());
    assert_eq!(nets(&folder), 1, "now the third one's own");

    // Not saved, but the user was asked: nothing is left.
    third.end_recovery();
    assert_eq!(nets(&folder), 0);
    assert!(program(&folder).recovery.found.is_empty());
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_saved_net_is_kept_no_more_and_a_newer_file_is_not_written_over() {
    let folder = folder("saved");
    let file = folder.join("net.pnml");
    let mut app = program(&folder);
    add_place(&mut app.net, Pos2::ZERO);
    write_now(&mut app);
    app.save_file(file.clone()).unwrap();
    assert_eq!(app.keep_unsaved(), None);
    assert_eq!(nets(&folder), 0);

    add_place(&mut app.net, Pos2::new(100.0, 0.0));
    write_now(&mut app);
    drop(app);
    let mut next = program(&folder);
    assert_eq!(next.recovery.found[0].file.as_ref(), Some(&file));
    next.recovery.found.clear();
    drop(next);

    // The file changed after: the net comes back without it.
    let later = SystemTime::now() + Duration::from_secs(60);
    let handle = File::options().write(true).open(&file).unwrap();
    handle.set_modified(later).unwrap();
    drop(handle);
    let mut next = program(&folder);
    assert_eq!(next.recovery.found[0].file, None);
    next.discard(0);
    assert_eq!(nets(&folder), 0);
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_file_is_replaced_whole() {
    let folder = folder("whole");
    let path = folder.join("net.json");
    writing::write(&path, "first, the longer one").unwrap();
    writing::write(&path, "second").unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
    // One that may not be written stays, and nothing is left beside it.
    let known = std::fs::metadata(&path).unwrap().permissions();
    let mut locked = known.clone();
    locked.set_readonly(true);
    std::fs::set_permissions(&path, locked).unwrap();
    assert!(writing::write(&path, "third").is_err());
    std::fs::set_permissions(&path, known).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
    let _ = std::fs::remove_dir_all(&folder);
}
