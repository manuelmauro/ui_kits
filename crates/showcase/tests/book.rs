//! The book (`book/`) checked without mdBook: every `{{#include}}` names a
//! file that exists, and an anchor that file opens and closes; every link
//! between the book's pages, and to a heading on one, resolves; and every
//! page is in `SUMMARY.md`. So renaming an example's `ANCHOR`, moving a
//! page or retitling a heading fails `just ci`, mdBook installed or not.
//! `just book` builds the book itself.

use std::{
    collections::{BTreeSet, HashMap},
    fs,
    path::{Component, Path, PathBuf},
};

/// The book's sources, `book/src`.
fn src() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../book/src")
}

/// `path` with its `.` and `..` worked out, without touching the disk.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// The id mdBook gives a heading: its text in lower case, spaces as `-`,
/// and nothing but letters, digits, `-` and `_` kept.
fn heading_id(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
            c if c.is_whitespace() => Some('-'),
            _ => None,
        })
        .collect()
}

/// The ids of a page's headings, outside code blocks, a repeat given
/// `-1`, `-2`... as mdBook does.
fn heading_ids(page: &str) -> BTreeSet<String> {
    let mut seen = HashMap::<String, usize>::new();
    let mut ids = BTreeSet::new();
    for line in prose_lines(page) {
        let Some(text) = line.strip_prefix('#') else {
            continue;
        };
        let text = text.trim_start_matches('#');
        if !text.starts_with(' ') {
            continue;
        }
        let id = heading_id(&text.replace('`', ""));
        let n = seen.entry(id.clone()).or_default();
        ids.insert(if *n == 0 {
            id.clone()
        } else {
            format!("{id}-{n}")
        });
        *n += 1;
    }
    ids
}

/// The lines of a page outside fenced code blocks.
fn prose_lines(page: &str) -> impl Iterator<Item = &str> {
    let mut fenced = false;
    page.lines().filter(move |line| {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            return false;
        }
        !fenced
    })
}

/// Every `{{#include target}}` on a page that isn't escaped (`\{{`),
/// code blocks included, as mdBook expands them there too.
fn includes(page: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = page;
    while let Some(at) = rest.find("{{#include") {
        let escaped = rest[..at].ends_with('\\');
        rest = &rest[at + "{{#include".len()..];
        let end = rest.find("}}").expect("an unclosed {{#include");
        if !escaped {
            out.push(rest[..end].trim());
        }
        rest = &rest[end..];
    }
    out
}

/// The targets of a page's links, `[text](target)` and `[label]: target`,
/// outside code blocks and inline code.
fn links(page: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in prose_lines(page) {
        // Inline code is every other piece between backticks.
        let prose: String = line
            .split('`')
            .enumerate()
            .filter(|(i, _)| i % 2 == 0)
            .map(|(_, piece)| piece)
            .collect::<Vec<_>>()
            .join(" ");
        let mut rest = prose.as_str();
        while let Some(at) = rest.find("](") {
            rest = &rest[at + 2..];
            let end = rest.find(')').expect("an unclosed link");
            out.push(rest[..end].trim().to_owned());
            rest = &rest[end..];
        }
        if let Some((label, target)) = prose.trim_start().split_once("]: ")
            && label.starts_with('[')
            && !label.contains(']')
        {
            out.push(target.trim().to_owned());
        }
    }
    out
}

/// What is wrong with an include of `target` from the page at `page`.
fn check_include(page: &Path, target: &str) -> Result<(), String> {
    let (file, anchor) = match target.split_once(':') {
        Some((file, anchor)) => (file, Some(anchor)),
        None => (target, None),
    };
    let path = normalize(&page.parent().unwrap().join(file));
    let text = fs::read_to_string(&path).map_err(|_| format!("no file {}", path.display()))?;
    let Some(anchor) = anchor else {
        return Ok(());
    };
    // Line numbers and ranges (`:10`, `:10:20`, `:10:`) need no anchor.
    if anchor.chars().all(|c| c.is_ascii_digit() || c == ':') {
        return Ok(());
    }
    let marks = |mark: &str| {
        text.lines()
            .position(|line| line.trim().ends_with(&format!("{mark}: {anchor}")))
    };
    match (marks("ANCHOR"), marks("ANCHOR_END")) {
        (Some(start), Some(end)) if start < end => Ok(()),
        (Some(_), Some(_)) => Err(format!("anchor {anchor} ends before it starts")),
        (None, _) => Err(format!("no ANCHOR: {anchor} in {}", path.display())),
        (_, None) => Err(format!("no ANCHOR_END: {anchor} in {}", path.display())),
    }
}

/// What is wrong with a link to `target` from the page at `page`, among
/// the book's `pages` (path from `book/src` to text). Links that leave
/// the book are not followed.
fn check_link(pages: &HashMap<PathBuf, String>, page: &Path, target: &str) -> Result<(), String> {
    if target.contains("://") || target.starts_with("mailto:") {
        return Ok(());
    }
    let (file, fragment) = match target.split_once('#') {
        Some((file, fragment)) => (file, Some(fragment)),
        None => (target, None),
    };
    let linked = if file.is_empty() {
        page.to_owned()
    } else {
        normalize(&page.parent().unwrap().join(file))
    };
    let text = pages
        .get(&linked)
        .ok_or_else(|| format!("no page {}", linked.display()))?;
    match fragment {
        Some(id) if !heading_ids(text).contains(id) => {
            Err(format!("no heading #{id} on {}", linked.display()))
        }
        _ => Ok(()),
    }
}

/// Every Markdown page under `book/src`, by its path from there.
fn pages() -> HashMap<PathBuf, String> {
    fn walk(root: &Path, dir: &Path, out: &mut HashMap<PathBuf, String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else if path.extension().is_some_and(|e| e == "md") {
                let text = fs::read_to_string(&path).unwrap();
                out.insert(path.strip_prefix(root).unwrap().to_owned(), text);
            }
        }
    }
    let mut out = HashMap::new();
    walk(&src(), &src(), &mut out);
    out
}

#[test]
fn every_include_and_link_in_the_book_resolves() {
    let pages = pages();
    let src = src();
    let mut errors = Vec::new();
    for (page, text) in &pages {
        for target in includes(text) {
            if let Err(e) = check_include(&src.join(page), target) {
                errors.push(format!(
                    "{}: {{{{#include {target}}}}}: {e}",
                    page.display()
                ));
            }
        }
        for target in links(text) {
            if let Err(e) = check_link(&pages, page, &target) {
                errors.push(format!("{}: ({target}): {e}", page.display()));
            }
        }
    }
    errors.sort();
    assert!(
        errors.is_empty(),
        "the book has broken references:\n{}",
        errors.join("\n")
    );
}

#[test]
fn every_page_is_in_the_summary() {
    let pages = pages();
    let summary = &pages[Path::new("SUMMARY.md")];
    let listed: BTreeSet<PathBuf> = links(summary)
        .into_iter()
        .filter(|target| !target.is_empty())
        .map(PathBuf::from)
        .collect();
    let unlisted: Vec<_> = pages
        .keys()
        .filter(|page| *page != Path::new("SUMMARY.md") && !listed.contains(*page))
        .collect();
    assert!(unlisted.is_empty(), "pages mdBook won't show: {unlisted:?}");
}

// The checks themselves, on pages of their own.
//
// Wrong answer: a check that only looks for the file, and so passes an
// anchor renamed in the example. Ruled out by the include whose file
// exists but whose anchor doesn't.

#[test]
fn an_include_needs_its_file_and_its_anchor() {
    let page = src().join("getting-started/quick-start.md");
    let example = "../../../crates/showcase/examples/book_neon.rs";
    assert_eq!(check_include(&page, &format!("{example}:screen")), Ok(()));
    assert!(check_include(&page, &format!("{example}:no_such_anchor")).is_err());
    assert!(check_include(&page, "../../../crates/showcase/examples/none.rs:screen").is_err());
}

#[test]
fn an_escaped_include_is_text() {
    assert_eq!(
        includes("`\\{{#include}}` and {{#include a.rs:b}}"),
        vec!["a.rs:b"]
    );
}

// Wrong answer: a check that finds the page and ignores the fragment, so
// a retitled heading goes unnoticed. Ruled out by the second link, to the
// same page, whose heading isn't there.
#[test]
fn a_link_needs_its_page_and_its_heading() {
    let pages = HashMap::from([
        (
            PathBuf::from("a/one.md"),
            "# One\n\n## The seam: `VisualState`\n".to_owned(),
        ),
        (PathBuf::from("b/two.md"), "# Two\n".to_owned()),
    ]);
    let from = Path::new("b/two.md");
    assert_eq!(
        check_link(&pages, from, "../a/one.md#the-seam-visualstate"),
        Ok(())
    );
    assert!(check_link(&pages, from, "../a/one.md#the-seam").is_err());
    assert!(check_link(&pages, from, "../a/three.md").is_err());
    assert!(check_link(&pages, from, "#two").is_ok());
    assert!(check_link(&pages, from, "#one").is_err());
    assert_eq!(check_link(&pages, from, "https://example.com/x.md"), Ok(()));
}

#[test]
fn links_in_code_are_not_links() {
    let page = "[a](one.md) `[b](two.md)`\n```\n[c](three.md)\n```\n[d]: four.md\n";
    assert_eq!(links(page), vec!["one.md", "four.md"]);
}

#[test]
fn repeated_headings_are_numbered() {
    let ids = heading_ids("# A\n## A\n## A\n");
    assert_eq!(
        ids,
        BTreeSet::from(["a".into(), "a-1".into(), "a-2".into()])
    );
}
