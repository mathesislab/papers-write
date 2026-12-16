//! Properties of any text a user may give: the names of files as the Finder sorts them, the name of a new review
//! file, and review.toml, read and written.

use std::cmp::Ordering;
use std::fs;

use proptest::prelude::*;

use crate::files::natural;
use crate::project::{MANIFEST, Project};

/// A text of the characters that matter: letters of either case, digits (leading zeros too), what TOML and names
/// make of, and characters of more than one byte, some whose lower case is more than one character.
fn text() -> impl Strategy<Value = String> {
    prop::collection::vec(
        prop::sample::select(vec![
            "a", "B", "z", "0", "1", "9", "007", "10", " ", "\n", "\t", ".", "-", "_", "/", "\\", "\"", "'", "\"\"\"",
            "=", "[", "]", "#", "{", "}", "é", "É", "—", "😀", "İ", "ẞ", "Æ", "e\u{301}", "\0",
        ]),
        0..12,
    )
    .prop_map(|parts| parts.concat())
}

proptest! {
    /// `natural` is an order (as `sort_by` needs it to be, or it may panic): opposite either way, and a < b < c
    /// gives a < c.
    #[test]
    fn natural_is_an_order(a in text(), b in text(), c in text()) {
        prop_assert_eq!(natural(&a, &b), natural(&b, &a).reverse());
        prop_assert_eq!(natural(&a, &a), Ordering::Equal);
        let mut sorted = [a, b, c];
        sorted.sort_by(|x, y| natural(x, y));
        prop_assert_ne!(natural(&sorted[0], &sorted[1]), Ordering::Greater);
        prop_assert_ne!(natural(&sorted[1], &sorted[2]), Ordering::Greater);
        prop_assert_ne!(natural(&sorted[0], &sorted[2]), Ordering::Greater);
    }

    /// Any review.toml is read or said not to be; never a panic.
    #[test]
    fn any_manifest_is_read_or_refused(body in text()) {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(MANIFEST), &body).unwrap();
        let _ = Project::open(dir.path());
    }

    /// What is set is what is read again, as `clean` leaves it, whatever it holds; the other keys and the comments
    /// are kept.
    #[test]
    fn what_is_set_is_read_again(title in text(), short in text(), journal in text()) {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(MANIFEST), "# kept\nmanuscript = \"paper.pdf\"\n").unwrap();
        let mut project = Project::open(dir.path()).unwrap();
        project.set_title(Some(title.clone())).unwrap();
        project.set_short(Some(short.clone())).unwrap();
        project.set_journal(Some(journal.clone())).unwrap();
        let clean = |t: &str| Some(t.trim().to_string()).filter(|t| !t.is_empty());
        let reopened = Project::open(dir.path()).unwrap();
        prop_assert_eq!(reopened.manifest.title, clean(&title));
        prop_assert_eq!(reopened.manifest.short, clean(&short));
        prop_assert_eq!(reopened.manifest.journal, clean(&journal));
        let written = fs::read_to_string(dir.path().join(MANIFEST)).unwrap();
        prop_assert!(written.starts_with("# kept\nmanuscript = \"paper.pdf\"\n"), "{}", written);
    }

    /// A new review file of any name is made in the project's folder, or refused; never elsewhere.
    #[test]
    fn a_new_review_file_is_in_the_folder(name in text()) {
        let dir = tempfile::tempdir().unwrap();
        let inner = dir.path().join("project");
        fs::create_dir(&inner).unwrap();
        let mut project = Project::open(&inner).unwrap();
        let _ = project.create(crate::ReviewFile::New(&name));
        for entry in fs::read_dir(dir.path()).unwrap().flatten() {
            prop_assert_eq!(entry.path(), inner.clone());
        }
        for entry in fs::read_dir(&inner).unwrap().flatten() {
            prop_assert!(entry.path().is_file(), "{}", entry.path().display());
        }
    }
}
