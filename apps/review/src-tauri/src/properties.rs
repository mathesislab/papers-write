//! Properties of any text a PDF, Crossref or the user may give: the manuscript's id and title, the name of the
//! review's folder and of an export, a due date, and a search of the references.

use std::fs;
use std::path::Path;

use proptest::prelude::*;
use serde_json::json;

use crate::export::check_name;
use crate::manuscript::{folder_name, id_in, id_of_doi, title_of};
use crate::parse_due;

/// A text of the characters that matter: ids and DOIs, markup and entities, BibTeX, separators, whitespace and
/// characters of more than one byte.
fn text() -> impl Strategy<Value = String> {
    prop::collection::vec(
        prop::sample::select(vec![
            "tc", "egusphere", "-", "2024", "123", "10.5194/", "a", "B", " ", "\n", "\t", ".", "/", ":", "\\", "<",
            ">", "<i>", "</i>", "&amp;", "&", "{", "}", "@", ",", "=", "\"", "%", "é", "—", "😀", "İ", "e\u{301}",
            "\u{7}",
        ]),
        0..14,
    )
    .prop_map(|parts| parts.concat())
}

proptest! {
    /// An id found is one of `<journal>-<year>-<number>`, in the text, in lower case.
    #[test]
    fn an_id_found_is_in_the_text(text in text()) {
        if let Some(id) = id_in(&text) {
            let parts: Vec<&str> = id.split('-').collect();
            prop_assert_eq!(parts.len(), 3, "{}", id);
            prop_assert!((2..=12).contains(&parts[0].len()) && parts[0].bytes().all(|b| b.is_ascii_lowercase()));
            prop_assert!(parts[1].len() == 4 && parts[1].bytes().all(|b| b.is_ascii_digit()));
            prop_assert!((1..=6).contains(&parts[2].len()) && parts[2].bytes().all(|b| b.is_ascii_digit()));
            prop_assert!(text.to_lowercase().contains(&id), "{} in {:?}", id, text);
        }
    }

    /// The id of a DOI is all of its suffix.
    #[test]
    fn the_id_of_a_doi_is_its_suffix(doi in text()) {
        if let Some(id) = id_of_doi(&doi) {
            prop_assert_eq!(format!("10.5194/{id}"), doi.trim().to_lowercase());
        }
    }

    /// A title of a record is text without markup: not empty, no tag, one space between words.
    #[test]
    fn a_title_is_plain(title in text()) {
        if let Some(plain) = title_of(&json!({ "title": [title] })) {
            prop_assert!(!plain.is_empty() && !plain.contains('<'), "{:?}", plain);
            prop_assert_eq!(plain.split_whitespace().collect::<Vec<_>>().join(" "), plain);
        }
    }

    /// The folder of a review is one name, not hidden, without the spaces round it: made in the folder of the
    /// reviews, not elsewhere.
    #[test]
    fn a_folder_name_is_one_name(id in proptest::option::of(text()), stem in text()) {
        let name = folder_name(id.as_deref(), &Path::new("/x").join(format!("{stem}.pdf")));
        prop_assert!(!name.is_empty());
        prop_assert!(!name.contains(['/', ':']), "{:?}", name);
        prop_assert!(!name.starts_with('.'), "{:?}", name);
        prop_assert_eq!(name.trim(), name.as_str());
        prop_assert!(name != "." && name != "..");
    }

    /// A name for an export accepted is the name of one file in the export folder.
    #[test]
    fn an_export_name_is_one_file(name in text()) {
        if let Ok(name) = check_name(&name) {
            let pdf = format!("{name}.pdf");
            let file = Path::new("/p/export").join(&pdf);
            prop_assert_eq!(file.parent(), Some(Path::new("/p/export")));
            prop_assert_eq!(file.file_name().and_then(|n| n.to_str()), Some(pdf.as_str()));
        }
    }

    /// A due date is a date, read back the same; anything else said not to be.
    #[test]
    fn a_due_date_is_a_date(due in "[0-9 -]{0,12}|[0-9]{4}-[0-9]{2}-[0-9]{2}") {
        if let Ok(Some(date)) = parse_due(Some(&due)) {
            prop_assert_eq!(parse_due(Some(&date.to_string())), Ok(Some(date)));
            prop_assert_eq!(date.to_string().len(), 10);
        }
    }

    /// A search of references whatever the titles and the query: each hit's title is the item's, its marks aside.
    #[test]
    fn a_search_marks_the_title(titles in prop::collection::vec(text(), 1..4), query in text()) {
        let dir = tempfile::tempdir().unwrap();
        let entries: String = titles
            .iter()
            .enumerate()
            .map(|(i, t)| format!("@article{{k{i},\n  title = {{{}}},\n  year = {{2020}},\n}}\n", t.replace(['{', '}', '\\'], "")))
            .collect();
        let bib = dir.path().join("refs.bib");
        fs::write(&bib, entries).unwrap();
        if let Ok(library) = papers_core::Library::load(&[bib]) {
            for query in [query.as_str(), ""] {
                for hit in crate::refs::search(&library, query, 10).hits {
                    let title: String = hit.title.iter().map(|s| s.text.as_str()).collect();
                    prop_assert_eq!(title, hit.item.title.clone());
                }
            }
        }
    }
}
