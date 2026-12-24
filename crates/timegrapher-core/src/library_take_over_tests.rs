//! The copy of the app left open takes the library over (#3491).

use super::*;

fn scratch(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("tg-take-over-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    root
}

/// Once the copy holding the library has ended, the one left takes it
/// over: it may change it, sees what the other wrote, and holds the lock.
#[test]
fn the_copy_left_open_takes_the_library_over() {
    let root = scratch("left");
    let mut first = Library::create(&root).unwrap();
    let mut second = Library::open(&root).unwrap();
    assert!(second.held_elsewhere() && !first.held_elsewhere());
    assert!(!second.take_over() && !second.take_over(), "still held");
    assert!(second.add(&Watch::new("Daytona")).is_err());
    first.add(&Watch::new("Pepsi")).unwrap();
    drop(first);
    assert!(!second.take_over(), "free once is not enough");
    assert!(second.take_over());
    assert_eq!(second.read_only, None);
    assert_eq!(second.watches.len(), 1, "read again");
    second.add(&Watch::new("Daytona")).unwrap();
    assert!(!second.take_over(), "already its own");
    assert!(Library::open(&root).unwrap().held_elsewhere());
    drop(second);
    let _ = fs::remove_dir_all(&root);
}

/// The copy holding the library lets go of its lock for a moment as it
/// opens it again: the other never takes it over for that.
#[test]
fn a_lock_let_go_of_for_a_moment_is_not_taken() {
    let root = scratch("moment");
    let first = Library::create(&root).unwrap();
    let mut second = Library::open(&root).unwrap();
    for _ in 0..3 {
        assert!(!second.take_over());
    }
    drop(first);
    assert!(!second.take_over());
    let first = Library::open(&root).unwrap();
    assert_eq!(first.read_only, None, "asking holds no lock");
    assert!(!second.take_over());
    drop(first);
    assert!(!second.take_over(), "counted afresh");
    assert!(second.take_over());
    drop(second);
    let _ = fs::remove_dir_all(&root);
}

/// A library read only for another reason, or moved away by the copy that
/// held it, is not taken over, and nothing is made where it was.
#[test]
fn only_a_library_another_copy_held_and_left_is_taken_over() {
    let root = scratch("other");
    let mut first = Library::create(&root).unwrap();
    let mut read = Library::read(&root).unwrap();
    let mut second = Library::open(&root).unwrap();
    first.unlock();
    assert!(!first.take_over() && !first.take_over(), "being moved");
    assert!(!read.take_over() && !read.take_over(), "opened to read");
    let to = scratch("other-to");
    move_library(&root, &to).unwrap();
    assert!(!second.take_over() && !second.take_over());
    assert!(second.held_elsewhere() && !root.exists());
    let _ = fs::remove_dir_all(&to);
}

/// A library moved across disks is copied, then deleted where it was with
/// `library.toml` first and its lock let go: the copy that read it never
/// takes over a folder being deleted (Vernon 407 on #3842).
#[test]
fn a_library_being_deleted_after_a_move_is_not_taken_over() {
    let root = scratch("deleted");
    let first = Library::create(&root).unwrap();
    let mut second = Library::open(&root).unwrap();
    assert!(second.held_elsewhere());
    fs::remove_file(root.join(LIBRARY_FILE)).unwrap();
    drop(first);
    assert!(!second.take_over() && !second.take_over());
    assert!(second.held_elsewhere());
    drop(second);
    let _ = fs::remove_dir_all(&root);
}
