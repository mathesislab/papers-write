//! From a PDF to its source: the place clicked in a PDF (⌃-click in the pdf.js view), and that file opened with the
//! cursor there. Exactly where the build left a map beside the PDF: texmark's `<pdf>.srcmap.json` (`texmark sync
//! backward`, from the PDF to its Markdown), else SyncTeX's `<pdf>.synctex.gz` (`synctex edit`, to its LaTeX).
//! Only for a PDF made from the project's sources (`built_from`): another PDF kept in the project goes nowhere.
//! Otherwise by the words clicked, searched in every source file of the project, so chapters, `\include`,
//! `\includeonly` and draft passes need nothing of their own: the word clicked where the words around it are those it
//! has in the PDF, in their order (`word_place`); else the line of the PDF where its longest run of words is
//! (`write_core::srcmap::find_text`). Where several places match as well (an older copy of a paragraph in notes), the
//! PDF's own source (`paper.md` for `paper.pdf`), then the most recently changed file. With a map too, the word is
//! placed by the words around it: on the map's line, or wherever in that file they are found in order.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use tauri::AppHandle;
use write_core::project;
use write_core::srcmap;

/// The folder whose sources a PDF is searched in: its project's, else the PDF's folder, or the one above a build
/// folder (`build`, `build-full`, …).
fn root_of(pdf: &Path) -> Option<PathBuf> {
    if let Some(root) = project::find(pdf) {
        return Some(root);
    }
    let dir = pdf.parent()?;
    let built = dir.file_name().is_some_and(|n| n.to_string_lossy().starts_with("build"));
    Some(if built { dir.parent()?.to_path_buf() } else { dir.to_path_buf() })
}

/// The source files of `root`: its Markdown and LaTeX documents, not those of build folders (`build*`: the LaTeX
/// texmark writes there would match as well as its Markdown).
fn sources(root: &Path) -> Vec<PathBuf> {
    project::documents(root)
        .into_iter()
        .filter(|rel| !rel.components().any(|c| c.as_os_str().to_string_lossy().starts_with("build")))
        .map(|rel| root.join(rel))
        .collect()
}

/// The UTF-16 offset (as the editor counts) of `column` (bytes) in line `line` (1-based) of `text`.
fn offset_of(text: &str, line: u32, column: usize) -> usize {
    let mut at = 0;
    for (i, l) in text.split_inclusive('\n').enumerate() {
        if i as u32 + 1 == line {
            let column = column.min(l.len());
            let column = (0..=column).rev().find(|c| l.is_char_boundary(*c)).unwrap_or(0);
            return at + l[..column].encode_utf16().count();
        }
        at += l.encode_utf16().count();
    }
    at
}

/// Whether `pdf` is one made from the sources `files`: the build left a map beside it, it is in a build folder
/// (`build`, `build-full`, …), or one of the sources has its name (`paper.md` for `paper.pdf`). Any other PDF (a
/// reference, another version of the paper kept in the project) has no source to go to, however alike its words.
fn built_from(pdf: &Path, files: &[PathBuf]) -> bool {
    beside(pdf, ".srcmap.json").is_some()
        || beside(pdf, ".synctex.gz").is_some()
        || pdf.parent().and_then(Path::file_name).is_some_and(|n| n.to_string_lossy().starts_with("build"))
        || files.iter().any(|f| f.file_stem().is_some() && f.file_stem() == pdf.file_stem())
}

/// Where the text clicked in `pdf` is in its sources: the file, and the UTF-16 offset of the words found; none for a
/// PDF that was not made from them (`built_from`).
pub fn find(pdf: &Path, text: &str, word: &str, around: &Around) -> Option<(PathBuf, usize, usize)> {
    let root = root_of(pdf)?;
    let files = sources(&root);
    if !built_from(pdf, &files) {
        return None;
    }
    let texts: Vec<String> = files.iter().map(|f| std::fs::read_to_string(f).unwrap_or_default()).collect();
    let modified = |i: usize| std::fs::metadata(&files[i]).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
    // the PDF's own source first among equals (`paper.md` for `paper.pdf`), then the file changed last
    let own = |i: usize| files[i].file_stem().is_some() && files[i].file_stem() == pdf.file_stem();
    // the word clicked where its neighbours are those of the PDF, in any of the sources: sure enough with a few of
    // them in order, whatever line of the PDF it was read on
    let by_word = texts
        .iter()
        .enumerate()
        .filter_map(|(i, t)| word_place(t, word, around, None).map(|(score, _, from, to)| (score, i, from, to)))
        .filter(|(score, ..)| *score >= SURE)
        .max_by(|a, b| a.0.cmp(&b.0).then(own(a.1).cmp(&own(b.1))).then_with(|| modified(a.1).cmp(&modified(b.1))).then(b.1.cmp(&a.1)));
    if let Some((_, i, from, to)) = by_word {
        return Some((files[i].clone(), utf16_of(&texts[i], from), utf16_of(&texts[i], to)));
    }
    // else by the words of the line clicked
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    let places = srcmap::find_text(&refs, text);
    // among equals the PDF's own source, then the file changed last, then the first place
    let place = places.iter().rev().max_by_key(|p| (own(p.text), modified(p.text)))?;
    let (from, to) = span_of(&texts[place.text], place.line, place.column, word, around);
    Some((files[place.text].clone(), from, to))
}

/// The words around the word clicked in a PDF, which pick its place in the source line among the word's places there.
#[derive(serde::Deserialize, Default, Clone)]
pub struct Around {
    #[serde(default)]
    before: Vec<String>,
    #[serde(default)]
    after: Vec<String>,
}

/// The words of a text as they compare: lower case, letters and digits, two at least.
fn words_of(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 1).map(str::to_string).collect()
}

/// How many words two runs have in common, in the same order (their longest common subsequence): what a source has
/// between the words of its PDF (a citation's key, a command, an address) or the PDF between the source's (a citation
/// as printed, a number) is skipped, where counting the words either side whatever their order took a common word's
/// other places for this one.
fn in_order(a: &[&str], b: &[String]) -> usize {
    let mut row = vec![0usize; b.len() + 1];
    for x in a {
        let mut diagonal = 0;
        for (j, y) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = if x == y { diagonal + 1 } else { above.max(row[j]) };
            diagonal = above;
        }
    }
    row[b.len()]
}

/// How many words of the source either side of a word are compared with those the PDF has around it: more than the
/// PDF gives (six), the source having words of its own between them.
const CONTEXT: usize = 12;
/// The words in common, in order, either side of a word that make its place the one clicked wherever it is in the
/// text, rather than a place of the same word.
const SURE: usize = 3;

/// The place of the word clicked in `text` by the words it had around it in the PDF (`around`), among all its places
/// there: the one with the most of them in common in order, either side; among equals the nearest to line `near`
/// (1-based) when given, else the first. Its score, its line, and its start and end in bytes; none when the word is
/// not in the text.
fn word_place(text: &str, word: &str, around: &Around, near: Option<u32>) -> Option<(usize, u32, usize, usize)> {
    let target = word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    if target.is_empty() {
        return None;
    }
    // the words of the text as they compare (`words_of`), with where each starts and ends
    let mut tokens: Vec<(usize, usize, String)> = Vec::new();
    let mut start = None;
    for (i, c) in text.char_indices().chain(std::iter::once((text.len(), ' '))) {
        match (c.is_alphanumeric(), start) {
            (true, None) => start = Some(i),
            (false, Some(from)) => {
                tokens.push((from, i, text[from..i].to_lowercase()));
                start = None;
            }
            _ => {}
        }
    }
    let line_of = |byte: usize| text[..byte].bytes().filter(|b| *b == b'\n').count() as u32 + 1;
    let mut best: Option<(usize, u32, u32, usize, usize)> = None;
    for (k, (from, to, token)) in tokens.iter().enumerate() {
        if *token != target {
            continue;
        }
        let long = |t: &&(usize, usize, String)| t.2.chars().count() > 1;
        let mut before: Vec<&str> = tokens[..k].iter().rev().filter(long).take(CONTEXT).map(|t| t.2.as_str()).collect();
        before.reverse();
        let after: Vec<&str> = tokens[k + 1..].iter().filter(long).take(CONTEXT).map(|t| t.2.as_str()).collect();
        let score = in_order(&before, &around.before) + in_order(&after, &around.after);
        let line = line_of(*from);
        let distance = near.map_or(0, |n| n.abs_diff(line));
        if best.is_none_or(|(s, d, ..)| score > s || (score == s && distance < d)) {
            best = Some((score, distance, line, *from, *to));
        }
    }
    best.map(|(score, _, line, from, to)| (score, line, from, to))
}

/// The UTF-16 offset (as the editor counts) of byte `at` of `text`.
fn utf16_of(text: &str, at: usize) -> usize {
    text[..at].encode_utf16().count()
}

/// What to mark in line `line` (1-based) of `text`: the word clicked, at its place in the line whose neighbours are
/// most like those it had in the PDF (`around`), the nearest to byte `column` among equals; else the word at `column`.
/// Its start and end as UTF-16 offsets of `text`, as the editor counts.
fn span_of(text: &str, line: u32, column: usize, word: &str, around: &Around) -> (usize, usize) {
    let content = text.split('\n').nth(line.saturating_sub(1) as usize).unwrap_or("");
    let column = column.min(content.len());
    let word = word.trim_matches(|c: char| !c.is_alphanumeric());
    let lower = content.to_lowercase();
    let is_word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric());
    let mut best: Option<(usize, usize, usize)> = None;
    if !word.is_empty() && lower.len() == content.len() {
        let target = word.to_lowercase();
        let mut from = 0;
        while let Some(i) = lower[from..].find(&target).map(|i| from + i) {
            from = i + target.len();
            if is_word(content[..i].chars().next_back()) || is_word(content[i + target.len()..].chars().next()) {
                continue;
            }
            // some words either side, cut where a character starts
            let a = (i.saturating_sub(120)..=i).find(|&k| content.is_char_boundary(k)).unwrap_or(i);
            let end = i + target.len();
            let b = (end..=(end + 120).min(content.len())).rev().find(|&k| content.is_char_boundary(k)).unwrap_or(end);
            let before = words_of(&content[a..i]);
            let after = words_of(&content[end..b]);
            let score = before.iter().rev().take(6).filter(|w| around.before.contains(w)).count()
                + after.iter().take(6).filter(|w| around.after.contains(w)).count();
            let distance = i.abs_diff(column);
            if best.is_none_or(|(s, d, _)| score > s || (score == s && distance < d)) {
                best = Some((score, distance, i));
            }
        }
    }
    let (start, end) = match best {
        Some((_, _, i)) => (i, i + word.len()),
        None => {
            let rest = content.get(column..).unwrap_or("");
            let len = rest.find(|c: char| c.is_whitespace()).unwrap_or(rest.len());
            (column, column + len)
        }
    };
    (offset_of(text, line, start), offset_of(text, line, end))
}

/// How long a lookup in a build's map may take (`texmark sync`, `synctex`): past it, the words are used.
const LIMIT: std::time::Duration = std::time::Duration::from_secs(4);

/// A command's output, the command stopped when it takes longer than a limit.
trait Within {
    fn output_within(&mut self, limit: std::time::Duration) -> std::io::Result<std::process::Output>;
}

impl Within for std::process::Command {
    fn output_within(&mut self, limit: std::time::Duration) -> std::io::Result<std::process::Output> {
        use std::io::Read;
        let mut child = self.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn()?;
        let start = std::time::Instant::now();
        loop {
            if let Some(status) = child.try_wait()? {
                let mut stdout = Vec::new();
                if let Some(mut out) = child.stdout.take() {
                    out.read_to_end(&mut stdout)?;
                }
                return Ok(std::process::Output { status, stdout, stderr: Vec::new() });
            }
            if start.elapsed() > limit {
                let _ = child.kill();
                let _ = child.wait();
                return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "took too long"));
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
    }
}

/// A place in a PDF: its page (from 1) and a point of it in PDF points from the page's top left, as SyncTeX takes it.
#[derive(serde::Deserialize, Clone, Copy)]
pub struct At {
    page: u32,
    x: f64,
    y: f64,
}

/// The beside-file of `pdf` with `suffix` (`.srcmap.json`, `.synctex.gz`), if the build left one.
fn beside(pdf: &Path, suffix: &str) -> Option<PathBuf> {
    let file = pdf.with_file_name(format!("{}{suffix}", pdf.file_stem()?.to_string_lossy()));
    file.is_file().then_some(file)
}

/// The source file and line (1-based) of the place `at` of `pdf`, from the map the build left beside it; none
/// without one, or when it says nothing there.
fn exact(pdf: &Path, at: At) -> Option<(PathBuf, u32)> {
    if beside(pdf, ".srcmap.json").is_some() {
        let texmark = crate::build::find_tool("texmark").ok()?;
        let out = std::process::Command::new(texmark)
            .args(["sync", "backward", "--pdf"])
            .arg(pdf)
            .args([at.page.to_string(), at.x.to_string(), at.y.to_string()])
            .env("PATH", crate::build::search_path(None))
            .stdin(std::process::Stdio::null())
            .output_within(LIMIT)
            .ok()?;
        let found: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
        let file = PathBuf::from(found.get("file")?.as_str()?);
        let line = found.get("line")?.as_u64()? as u32;
        return file.is_file().then_some((file, line));
    }
    beside(pdf, ".synctex.gz")?;
    let synctex = crate::build::find_tool("synctex").ok()?;
    let out = std::process::Command::new(synctex)
        .arg("edit")
        .arg("-o")
        .arg(format!("{}:{}:{}:{}", at.page, at.x, at.y, pdf.display()))
        .env("PATH", crate::build::search_path(None))
        .stdin(std::process::Stdio::null())
        .output_within(LIMIT)
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let field = |name: &str| text.lines().find_map(|l| l.strip_prefix(name)).map(str::trim);
    let file = PathBuf::from(field("Input:")?);
    let file = if file.is_absolute() { file } else { pdf.parent()?.join(file) };
    let line: u32 = field("Line:")?.parse().ok()?;
    (file.is_file() && line > 0).then_some((file, line))
}

/// Where text read off the preview (a block of it, and the word clicked) is in `text`, the document as typed: the
/// start and end (UTF-16) of the word clicked, else of the words found; none when nothing matches.
#[papers_guard::command]
pub fn place_in_text(text: String, query: String, word: String, around: Option<Around>) -> Option<(usize, usize)> {
    let around = around.unwrap_or_default();
    // the word clicked where its neighbours are those of the preview; else by the words of its block
    if let Some((_, _, from, to)) = word_place(&text, &word, &around, None).filter(|(score, ..)| *score >= SURE) {
        return Some((utf16_of(&text, from), utf16_of(&text, to)));
    }
    let place = srcmap::find_text(&[&text], &query).into_iter().next()?;
    Some(span_of(&text, place.line, place.column, &word, &around))
}

/// A box of a PDF: its page, its left and baseline in PDF points from the page's top left, its size.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy)]
pub struct Box {
    page: u32,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

/// Where line `line` (1-based) of `source` is in `pdf`, from the map the build left beside it: texmark's
/// (`texmark sync forward`) for a Markdown source, SyncTeX's (`synctex view`) for a LaTeX one; none without one.
#[papers_guard::command]
pub async fn pdf_boxes(pdf: String, source: String, line: u32) -> Option<Vec<Box>> {
    tauri::async_runtime::spawn_blocking(move || {
        let pdf = Path::new(&pdf);
        if beside(pdf, ".srcmap.json").is_some() && !source.ends_with(".tex") {
            let texmark = crate::build::find_tool("texmark").ok()?;
            let out = std::process::Command::new(texmark)
                .args(["sync", "forward", &format!("{source}:{line}"), "--pdf"])
                .arg(pdf)
                .env("PATH", crate::build::search_path(None))
                .stdin(std::process::Stdio::null())
            .output_within(LIMIT)
                .ok()?;
            let found: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
            let boxes = if found.is_array() { found } else { serde_json::Value::Array(vec![found]) };
            return serde_json::from_value(boxes).ok();
        }
        beside(pdf, ".synctex.gz")?;
        let synctex = crate::build::find_tool("synctex").ok()?;
        let out = std::process::Command::new(synctex)
            .args(["view", "-i", &format!("{line}:0:{source}"), "-o"])
            .arg(pdf)
            .env("PATH", crate::build::search_path(None))
            .stdin(std::process::Stdio::null())
            .output_within(LIMIT)
            .ok()?;
        // records of `Page:`, `x:`, `y:`, `W:`, `H:` lines (`h:` and `v:` before them are the same, unrounded)
        let text = String::from_utf8_lossy(&out.stdout);
        let mut boxes = Vec::new();
        let mut page = None;
        let mut fields = std::collections::HashMap::new();
        for l in text.lines() {
            let Some((k, v)) = l.split_once(':') else { continue };
            match k {
                "Page" => page = v.trim().parse().ok(),
                "h" | "v" | "W" | "H" => {
                    fields.insert(k, v.trim().parse::<f64>().unwrap_or(0.0));
                }
                _ => {}
            }
            if k == "H"
                && let (Some(page), Some(&x), Some(&y), Some(&w), Some(&h)) = (page, fields.get("h"), fields.get("v"), fields.get("W"), fields.get("H"))
            {
                boxes.push(Box { page, x, y, width: w, height: h });
            }
        }
        (!boxes.is_empty()).then_some(boxes)
    })
    .await
    .ok()
    .flatten()
}

/// ⌃-click in a PDF: the source of the place clicked opened at it (as the sidebar's search opens a match), exactly
/// from the build's map when there is one, else by the words clicked; false when it is found in none of the sources.
#[papers_guard::command]
pub async fn open_source_at(app: AppHandle, pdf: String, text: String, at: Option<At>, word: Option<String>, around: Option<Around>) -> Result<bool, String> {
    let word = word.unwrap_or_default();
    let around = around.unwrap_or_default();
    let found = tauri::async_runtime::spawn_blocking(move || {
        let pdf = Path::new(&pdf);
        if let Some((file, line)) = at.and_then(|at| exact(pdf, at)) {
            let source = std::fs::read_to_string(&file).unwrap_or_default();
            // the word clicked where its neighbours are those of the PDF: on the map's line, or near it (the map
            // gives a line of the LaTeX exactly, its Markdown line by its words); a place elsewhere in the file only
            // when it is sure and the map's line has no such place
            let (from, to) = match word_place(&source, &word, &around, Some(line)) {
                Some((score, found, from, to)) if found == line || score >= SURE => (utf16_of(&source, from), utf16_of(&source, to)),
                _ => span_of(&source, line, 0, &word, &around),
            };
            return Some((file, from, to));
        }
        find(pdf, &text, &word, &around)
    })
    .await
    .map_err(|e| e.to_string())?;
    match found {
        Some((path, from, to)) => {
            crate::sidebar::open_marked(&app, &path, from, to)?;
            Ok(true)
        }
        None => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_word_clicked_is_marked_where_it_is_in_the_line_found() {
        let text = "intro\nThe sea level rises, as the sea warms.\n";
        let line2 = 6;
        // after the run found (from its column), else from the start
        let none = Around::default();
        assert_eq!(span_of(text, 2, "The sea level rises, as ".len(), "sea", &none), (line2 + 28, line2 + 31));
        assert_eq!(span_of(text, 2, 0, "level", &none), (line2 + 8, line2 + 13));
        // a word not there: the word at the column
        assert_eq!(span_of(text, 2, 4, "ocean", &none), (line2 + 4, line2 + 7));
        // punctuation around the word clicked is not its
        assert_eq!(span_of(text, 2, 0, "rises,", &none), (line2 + 14, line2 + 19));
    }

    #[test]
    fn the_place_of_the_word_whose_neighbours_are_those_in_the_pdf() {
        let text = "x\nThe contributions modelled for the AR4 summed. Each contribution has its own pattern, divided into its contributions. P2 was first.\n";
        let line2 = 2;
        let around = Around { before: vec!["divided".into(), "into".into(), "its".into()], after: vec!["p2".into(), "was".into(), "first".into()] };
        let (from, _) = span_of(text, 2, 0, "contributions", &around);
        assert_eq!(from - line2, text.lines().nth(1).unwrap().rfind("contributions").unwrap());
        // no neighbours: the first place
        let (from, _) = span_of(text, 2, 0, "contributions", &Around::default());
        assert_eq!(from - line2, 4);
    }

    fn around(before: &str, after: &str) -> Around {
        Around { before: words_of(before), after: words_of(after) }
    }

    #[test]
    fn only_a_pdf_made_from_the_sources_is_searched_in_them() {
        let root = std::env::temp_dir().join(format!("pdfsync-built-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("build")).unwrap();
        let text = "The sea level rises along the coast, as the ocean warms and the ice sheets melt.\n";
        std::fs::write(root.join("main.md"), text).unwrap();
        let around = Around { before: vec!["sea".into(), "level".into()], after: vec!["along".into(), "the".into(), "coast".into()] };
        let found = |pdf: &str| find(&root.join(pdf), "The sea level rises along the coast", "rises", &around).map(|f| f.0);
        // the PDF of the source, beside it or in a build folder
        assert_eq!(found("main.pdf"), Some(root.join("main.md")));
        assert_eq!(found("build/other.pdf"), Some(root.join("main.md")));
        // another PDF kept in the project, with the same words: no source
        assert_eq!(found("paper-draft.pdf"), None);
        // unless its build left a map beside it
        std::fs::write(root.join("paper-draft.synctex.gz"), "").unwrap();
        assert_eq!(found("paper-draft.pdf"), Some(root.join("main.md")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_common_word_is_found_by_its_neighbours_in_order_among_all_its_places() {
        let text = "There is a model of the ice sheet, and there is a record of the sea level.\n\n\
                    We note that there are few records [@kopp2014; @dutton2015], and there the model \\emph{fails} to follow them.\n\n\
                    Is there a model that follows the record? There is none.\n";
        // as the PDF has it: the citation printed, the emphasis without its command
        let at = around("few records (Kopp et al., 2014; Dutton et al., 2015), and", "the model fails to follow them");
        let (score, line, from, to) = word_place(text, "there", &at, None).unwrap();
        assert_eq!((line, &text[from..to]), (3, "there"));
        assert!(score >= SURE);
        assert_eq!(from, text.find("there the model").unwrap());
        // the same words around, in another order, are not its place: the first sentence has them all
        let at = around("the ice sheet, and", "is a record of the sea level");
        assert_eq!(word_place(text, "there", &at, None).unwrap().2, text.find("there is a record").unwrap());
        // "There" at the start of a sentence is the word too
        let at = around("that follows the record", "is none");
        assert_eq!(word_place(text, "there", &at, None).unwrap().2, text.find("There is none").unwrap());
    }

    #[test]
    fn among_places_as_good_the_nearest_to_the_line_of_the_map() {
        let text = "one there\ntwo there\nthree there\n";
        let none = Around::default();
        assert_eq!(word_place(text, "there", &none, Some(2)).unwrap().1, 2);
        assert_eq!(word_place(text, "there", &none, Some(3)).unwrap().1, 3);
        assert_eq!(word_place(text, "there", &none, None).unwrap().1, 1);
        assert!(word_place(text, "nowhere", &none, None).is_none());
        assert!(word_place(text, "—", &none, None).is_none());
    }

    #[test]
    fn offsets_count_utf16_of_the_bytes_before() {
        let text = "é first\nsecond";
        assert_eq!(utf16_of(text, "é ".len()), 2);
        assert_eq!(utf16_of(text, text.find("second").unwrap()), 8);
    }

    #[test]
    fn offsets_count_utf16_up_to_the_column() {
        let text = "é first\nsecond line\nthird";
        assert_eq!(offset_of(text, 1, 0), 0);
        assert_eq!(offset_of(text, 2, 0), 8);
        assert_eq!(offset_of(text, 2, 7), 15);
        assert_eq!(offset_of(text, 1, "é ".len()), 2);
    }
}
