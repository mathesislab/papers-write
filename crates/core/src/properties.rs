//! What must hold for any text a user may have, not only the examples of each module's tests: the code that cuts a
//! text by offsets (the review's diff and anchors, the comparisons) gives offsets inside the text and on its
//! characters, and the readers of a document (front matter, LaTeX, citations, words) never panic. Texts are drawn
//! from a few letters, white space, punctuation of the markups and characters of more than one byte, so that runs,
//! tokens and character boundaries are all met. A failure prints the smallest texts that make it.

use proptest::prelude::*;
use std::path::Path;

use crate::review::anchor::carry;
use crate::review::compare::{as_items, suggestions};
use crate::review::diff::{Diff, hunks};
use crate::review::record::{Kind, Record};
use crate::review::text::{after, before, blob_hash};

/// A text of the user's: letters, white space, the marks of Markdown, LaTeX and CriticMarkup, and characters of two,
/// three and four bytes.
fn text() -> impl Strategy<Value = String> {
    proptest::collection::vec(
        prop_oneof![
            Just("a"), Just("b"), Just("ab"), Just(" "), Just("\n"), Just("\n\n"), Just(","), Just("."), Just("-"),
            Just("é"), Just("—"), Just("😀"), Just("{"), Just("}"), Just("\\"), Just("$"), Just("#"), Just("["),
            Just("]"), Just("@"), Just("%"), Just("~"), Just("+"), Just("---\n"), Just(":"),
        ],
        0..40,
    )
    .prop_map(|parts| parts.concat())
}

/// A character boundary of `s` chosen by `pick` (0 to 1).
fn boundary(s: &str, pick: f64) -> usize {
    let bounds: Vec<usize> = s.char_indices().map(|(i, _)| i).chain([s.len()]).collect();
    bounds[((bounds.len() - 1) as f64 * pick) as usize]
}

fn on_chars(s: &str, r: &std::ops::Range<usize>) -> bool {
    r.start <= r.end && r.end <= s.len() && s.is_char_boundary(r.start) && s.is_char_boundary(r.end)
}

/// `a` with the range between `from` and `to` (0 to 1, in order or not) replaced by `with`.
fn edited(a: &str, from: f64, to: f64, with: &str) -> String {
    let (s, e) = (boundary(a, from.min(to)), boundary(a, from.max(to)));
    format!("{}{with}{}", &a[..s], &a[e..])
}

proptest! {
    #[test]
    fn the_hunks_turn_one_text_into_the_other(a in text(), b in text()) {
        let h = hunks(&a, &b);
        let (mut out, mut at, mut at_new) = (String::new(), 0, 0);
        for hunk in &h {
            prop_assert!(on_chars(&a, &hunk.old) && on_chars(&b, &hunk.new), "{h:?}");
            prop_assert!(at <= hunk.old.start && at_new <= hunk.new.start, "out of order: {h:?}");
            out += &a[at..hunk.old.start];
            out += &b[hunk.new.clone()];
            (at, at_new) = (hunk.old.end, hunk.new.end);
        }
        out += &a[at..];
        prop_assert_eq!(out, b);
    }

    #[test]
    fn a_place_carried_through_a_diff_is_a_place_of_the_new_text(a in text(), b in text(), p in 0.0..1.0f64) {
        let diff = Diff::new(&a, &b);
        let p = boundary(&a, p);
        let (s, e) = (diff.map_start(p), diff.map_end(p));
        prop_assert!(s <= b.len() && e <= b.len(), "{p} -> {s}, {e}");
        prop_assert!(b.is_char_boundary(s) && b.is_char_boundary(e), "{p} -> {s}, {e}");
    }

    #[test]
    fn a_record_carried_onto_an_edited_text_lands_inside_it(
        base in text(), from in 0.0..1.0f64, to in 0.0..1.0f64, insert in text(), comment in any::<bool>(),
        edit_from in 0.0..1.0f64, edit_to in 0.0..1.0f64, with in text(), stale in any::<bool>(), off in 0usize..80,
    ) {
        let (s, e) = (boundary(&base, from.min(to)), boundary(&base, from.max(to)));
        let mut rec = Record::blank("r".into(), if comment { Kind::Comment } else { Kind::Suggestion });
        rec.base = Some(blob_hash(&base));
        // the offsets as written, or ones a file edited elsewhere could hold (past the end, inside a character)
        (rec.start, rec.end) = if stale { (Some(off), Some(off / 2)) } else { (Some(s), Some(e)) };
        rec.prefix = Some(before(&base, s, 32).into());
        rec.exact = Some(base[s..e].into());
        rec.suffix = Some(after(&base, e, 32).into());
        rec.insert = (!comment).then_some(insert);
        let current = edited(&base, edit_from, edit_to, &with);
        let diff = Diff::new(&base, &current);
        for carried in [carry(&rec, Some((&base, &diff)), &current, &blob_hash(&current)), carry(&rec, None, &current, &blob_hash(&current))] {
            prop_assert!(on_chars(&current, &carried.range), "{carried:?} on {current:?}");
        }
    }

    #[test]
    fn the_suggestions_of_an_edited_copy_lie_on_the_text(a in text(), b in text()) {
        let list = suggestions(&a, &b);
        let items = as_items(&a, &list, "someone");
        prop_assert_eq!(items.len(), list.len());
    }

    #[test]
    fn the_readers_of_a_document_take_any_text(t in text(), name in "[a-z]{1,8}") {
        crate::project::words(&t);
        crate::srcmap::words(&t);
        crate::srcmap::markdown_line(&t, &t);
        crate::srcmap::find_text(&[&t], &name);
        crate::frontmatter::bibliography(&t);
        crate::frontmatter::chapters(&t);
        crate::frontmatter::formats(&t);
        crate::frontmatter::value(&t, &name);
        crate::frontmatter::with_bibliography(&t, &name);
        crate::latex::bibliography(&t);
        crate::latex::cited_keys(&t);
        crate::latex::with_bibliography(&t, &name);
        crate::latex::input_names(&t);
        crate::latex::labels(&t);
        crate::bib::cited_keys(&t);
        crate::notes::title_of(&t, Path::new("note.md"));
    }
}
