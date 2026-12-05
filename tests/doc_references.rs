//! Executable contract that the docs cite code that exists. Each segment of a
//! code-style name in a developer page or root doc, such as `Lifecycle::scan`
//! or `OWNER_GRACE`, is a word that some project file still holds, so a name
//! that leaves the code fails, though one whose old words survive elsewhere
//! does not; a doc that names a project file by path names one that exists;
//! and a source or config file that cites a wiki section, such as
//! `wiki/Setup-app.md#drafts`, cites a page that exists and a heading it has.
//! A link into another project, such as an upstream `README.md#section`, is
//! not checked.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// This test's own file, as a `/`-separated path from the project root.
const THIS_FILE: &str = "tests/doc_references.rs";

/// Docs outside `wiki/` whose code-style names and paths are checked.
const ROOT_DOCS: [&str; 3] = ["AGENTS.md", "CONTEXT.md", "README.md"];

/// Names the docs cite that come from outside the project, such as the
/// standard library, Windows, a dependency, or a lint, so no project file
/// defines them.
const EXTERNAL_NAMES: [&str; 1] = ["CancelIoEx"];

/// The extensions of the files whose words define names: code, config, and
/// scripts. Lockfiles and pictures define none.
const SOURCE_EXTENSIONS: [&str; 16] = [
    "rs", "ts", "tsx", "toml", "yml", "yaml", "json", "jsonc", "sh", "ps1", "nsh", "py", "css",
    "html", "rc", "in",
];

/// Directories that hold no project file: version control, dependencies,
/// and build, test, and local output.
const SKIPPED_DIRECTORIES: [&str; 10] = [
    "node_modules",
    "target",
    "dist",
    "gen",
    "binaries",
    "models",
    "artifacts",
    "coverage",
    "mutants.out",
    "mutants.out.old",
];

/// Hidden directories that hold project files; the walk skips every other
/// one, such as `.git` and `.scratch`.
const HIDDEN_PROJECT_DIRECTORIES: [&str; 3] = [".cargo", ".config", ".github"];

/// The extensions a code-style path must end with to be checked: a path to
/// anything else, such as a log or a program a build writes, names no
/// project file.
const PATH_EXTENSIONS: [&str; 17] = [
    "rs", "ts", "tsx", "toml", "yml", "yaml", "json", "jsonc", "sh", "ps1", "nsh", "py", "css",
    "html", "rc", "in", "md",
];

/// Cargo reruns a copied tree's up-to-date test binary, whose compile-time
/// `CARGO_MANIFEST_DIR` still names the original tree, so the value Cargo
/// sets at run time wins.
fn project_root() -> PathBuf {
    env::var_os("CARGO_MANIFEST_DIR")
        .map_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")), PathBuf::from)
}

/// The project's files, as `/`-separated paths from `root`. The walk follows
/// no symlink, since `tests/allow_policy.rs` rejects them.
fn project_files(root: &Path) -> io::Result<Vec<String>> {
    let mut found = Vec::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(relative) = pending.pop() {
        for entry in fs::read_dir(root.join(&relative))? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let kind = entry.file_type()?;
            let path = relative.join(&name);
            if kind.is_dir() {
                let hidden =
                    name.starts_with('.') && !HIDDEN_PROJECT_DIRECTORIES.contains(&name.as_str());
                let skipped = hidden
                    || SKIPPED_DIRECTORIES.contains(&name.as_str())
                    || entry.path().join("CACHEDIR.TAG").is_file();
                if !skipped {
                    pending.push(path);
                }
            } else if kind.is_file() {
                let parts: Vec<String> = path
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy().into_owned())
                    .collect();
                found.push(parts.join("/"));
            }
        }
    }
    found.sort();
    Ok(found)
}

fn extension(path: &str) -> &str {
    path.rsplit_once('.').map_or("", |(_, extension)| extension)
}

/// A project file's text, or `None` when it is not UTF-8, as a picture is not.
fn text_of(root: &Path, file: &str) -> io::Result<Option<String>> {
    match fs::read_to_string(root.join(file)) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::InvalidData => Ok(None),
        Err(error) => Err(error),
    }
}

/// Every word that a project file's code, config, or script holds, and every
/// file's name, which a doc may cite as `CODEOWNERS` or `hooks.nsh`.
fn defined_names(root: &Path, files: &[String]) -> io::Result<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    for file in files {
        let name = file.rsplit('/').next().unwrap_or(file);
        names.insert(name.to_owned());
        let script = file.starts_with(".config/mise/tasks/") || file.starts_with(".github/");
        // This file's tests name stale symbols on purpose, so its words
        // define nothing.
        if file == THIS_FILE || (!script && !SOURCE_EXTENSIONS.contains(&extension(file))) {
            continue;
        }
        let Some(text) = text_of(root, file)? else {
            continue;
        };
        names.extend(
            text.split(|character: char| !(character.is_ascii_alphanumeric() || character == '_'))
                .filter(|word| !word.is_empty())
                .map(str::to_owned),
        );
    }
    Ok(names)
}

/// The inline code spans of a Markdown text, outside fenced code blocks. A
/// span may wrap across the lines of its paragraph, so backticks pair within
/// a paragraph rather than a line.
fn code_spans(markdown: &str) -> Vec<&str> {
    let mut spans = Vec::new();
    let mut fenced = false;
    let mut paragraph_start = None;
    let mut offset: usize = 0;
    for line in markdown.split_inclusive('\n') {
        let line_start = offset;
        offset = offset.saturating_add(line.len());
        let trimmed = line.trim();
        let fence = trimmed.starts_with("```") || trimmed.starts_with("~~~");
        if fence || fenced || trimmed.is_empty() {
            if let Some(start) = paragraph_start.take() {
                paragraph_spans(
                    markdown.get(start..line_start).unwrap_or_default(),
                    &mut spans,
                );
            }
            fenced ^= fence;
            continue;
        }
        paragraph_start.get_or_insert(line_start);
    }
    if let Some(start) = paragraph_start {
        paragraph_spans(markdown.get(start..).unwrap_or_default(), &mut spans);
    }
    spans
}

/// Adds the code spans of one paragraph to `spans`.
fn paragraph_spans<'text>(paragraph: &'text str, spans: &mut Vec<&'text str>) {
    let mut parts = paragraph.split('`');
    parts.next();
    while let (Some(span), Some(_)) = (parts.next(), parts.next()) {
        spans.push(span);
    }
}

/// The segments of a span that reads as a code symbol, such as `a::B`,
/// `snake_case`, `camelCase`, `PascalCase`, `SCREAMING`, or `call()`: a
/// plain word, such as `none` or the state label `Idle`, reads as prose.
fn symbol_segments(span: &str) -> Option<Vec<&str>> {
    let called = span.strip_suffix("()");
    let path = called.unwrap_or(span);
    let segments: Vec<&str> = path.split("::").collect();
    let well_formed = segments.iter().all(|segment| {
        segment
            .chars()
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
            && segment
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || character == '_')
    });
    if !well_formed {
        return None;
    }
    let last = segments.last().copied().unwrap_or_default();
    let inner_underscore = last.trim_matches('_').contains('_');
    let humps = last
        .as_bytes()
        .windows(2)
        .any(|pair| matches!(pair, [lower, upper] if lower.is_ascii_lowercase() && upper.is_ascii_uppercase()));
    let screaming = last.len() > 2
        && last.chars().all(|character| {
            character.is_ascii_uppercase() || character.is_ascii_digit() || character == '_'
        });
    let symbol = segments.len() > 1 || called.is_some() || inner_underscore || humps || screaming;
    symbol.then_some(segments)
}

/// A span that reads as a path to a project file, such as
/// `apps/runtime/src/owner.rs`: no space, pattern, or placeholder, and an
/// extension a project file takes.
fn cited_path(span: &str) -> Option<&str> {
    let path = span.strip_prefix("./").unwrap_or(span);
    let plain = path.contains('/')
        && !path.contains(|character: char| {
            character.is_whitespace() || "*{}<>$%\\:".contains(character)
        })
        && !path.starts_with("http");
    (plain && PATH_EXTENSIONS.contains(&extension(path))).then_some(path)
}

/// What `doc` cites that no project file defines: symbols when `symbols`
/// holds, and paths always.
fn unresolved(
    doc: &str,
    text: &str,
    symbols: bool,
    names: &BTreeSet<String>,
    files: &[String],
) -> Vec<String> {
    let mut found = Vec::new();
    for span in code_spans(text) {
        if let Some(path) = cited_path(span) {
            let exists = files
                .iter()
                .any(|file| file == path || file.ends_with(&format!("/{path}")));
            if !exists {
                found.push(format!(
                    "{doc} cites the path `{span}`, which names no project file; cite the file as it is, or drop the citation"
                ));
            }
        } else if symbols && let Some(segments) = symbol_segments(span) {
            let missing = segments.iter().any(|segment| {
                !["crate", "self", "super", "Self", "std"].contains(segment)
                    && !names.contains(*segment)
                    && !EXTERNAL_NAMES.contains(segment)
            });
            if missing {
                found.push(format!(
                    "{doc} cites `{span}`, which no project file defines; cite the name the code uses, drop the citation, or add an outside name to EXTERNAL_NAMES"
                ));
            }
        }
    }
    found
}

/// The anchor GitHub gives a heading: lowercase, with link targets and
/// punctuation other than `-` and `_` dropped, and spaces as hyphens.
fn anchor(heading: &str) -> String {
    let mut text = String::new();
    let mut characters = heading.chars().peekable();
    while let Some(character) = characters.next() {
        if character == ']' && characters.peek() == Some(&'(') {
            for skipped in characters.by_ref() {
                if skipped == ')' {
                    break;
                }
            }
        } else {
            text.push(character);
        }
    }
    text.trim()
        .to_lowercase()
        .chars()
        .filter(|character| character.is_alphanumeric() || matches!(character, ' ' | '-' | '_'))
        .map(|character| if character == ' ' { '-' } else { character })
        .collect()
}

/// The anchors of a page's headings, a repeated one numbered as GitHub
/// numbers it.
fn anchors(markdown: &str) -> BTreeSet<String> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut found = BTreeSet::new();
    let mut fenced = false;
    for line in markdown.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        let heading = line.trim_start_matches('#');
        if fenced || heading.len() == line.len() || !heading.starts_with(' ') {
            continue;
        }
        let base = anchor(heading);
        let count = seen.entry(base.clone()).or_default();
        found.insert(if *count == 0 {
            base
        } else {
            format!("{base}-{count}")
        });
        *count = count.saturating_add(1);
    }
    found
}

/// Each `wiki/Page.md#anchor` citation in `text`, as its page and anchor. A
/// citation inside a URL names another project's file, so it is skipped.
fn section_citations(text: &str) -> Vec<(&str, &str)> {
    let mut citations = Vec::new();
    for (index, _) in text.match_indices(".md#") {
        let before = text.get(..index).unwrap_or_default();
        let page_start = before
            .rfind(|character: char| {
                !(character.is_ascii_alphanumeric() || character == '-' || character == '_')
            })
            .map_or(0, |found| found.saturating_add(1));
        let Some(prefix) = before
            .get(..page_start)
            .and_then(|prefix| prefix.strip_suffix("wiki/"))
        else {
            continue;
        };
        let token = prefix
            .rfind(char::is_whitespace)
            .and_then(|start| prefix.get(start..))
            .unwrap_or(prefix);
        if token.contains("://") {
            continue;
        }
        let after = text.get(index.saturating_add(4)..).unwrap_or_default();
        let anchor_end = after
            .find(|character: char| {
                !(character.is_ascii_alphanumeric() || character == '-' || character == '_')
            })
            .unwrap_or(after.len());
        if let (Some(page), Some(section)) = (before.get(page_start..), after.get(..anchor_end)) {
            citations.push((page, section));
        }
    }
    citations
}

/// What the section citations in `file` name that does not exist: a page
/// missing from `page_anchors`, or a heading missing from its page.
fn citation_violations(
    file: &str,
    text: &str,
    page_anchors: &BTreeMap<String, BTreeSet<String>>,
) -> Vec<String> {
    let mut found = Vec::new();
    for (page, section) in section_citations(text) {
        let page = format!("{page}.md");
        match page_anchors.get(&page) {
            None => found.push(format!(
                "{file} cites wiki/{page}#{section}, but no wiki page is named {page}; cite the page as it is named"
            )),
            Some(known) if !known.contains(section) => found.push(format!(
                "{file} cites {page}#{section}, a section the page does not have; cite a heading it has"
            )),
            Some(_) => {}
        }
    }
    found
}

/// Every unresolved citation in the project at `root`.
fn doc_reference_violations(root: &Path) -> io::Result<Vec<String>> {
    let files = project_files(root)?;
    let names = defined_names(root, &files)?;
    let wiki: Vec<&String> = files
        .iter()
        .filter(|file| file.starts_with("wiki/") && extension(file) == "md")
        .collect();
    let mut violations = Vec::new();
    // The user guide names what the setup app shows, not code, so only the
    // developer pages, which the sidebar lists after the user guide, and
    // the root docs are checked for symbols.
    let sidebar = fs::read_to_string(root.join("wiki/_Sidebar.md"))?;
    let Some((_, developer_section)) = sidebar.split_once("Developer docs") else {
        return Ok(vec![
            "wiki/_Sidebar.md has no Developer docs section, so no developer page would be checked for symbols; keep the section, or change this test to find the developer pages".to_owned(),
        ]);
    };
    let mut developer_pages = 0_usize;
    let mut page_anchors = BTreeMap::new();
    for page in &wiki {
        let text = fs::read_to_string(root.join(page.as_str()))?;
        let name = page.trim_start_matches("wiki/");
        let developer = developer_section.contains(&format!("]({name})"));
        developer_pages = developer_pages.saturating_add(usize::from(developer));
        violations.extend(unresolved(page, &text, developer, &names, &files));
        page_anchors.insert(name.to_owned(), anchors(&text));
    }
    if developer_pages == 0 {
        violations.push(
            "wiki/_Sidebar.md lists no page after Developer docs, so no developer page is checked for symbols".to_owned(),
        );
    }
    for doc in ROOT_DOCS
        .into_iter()
        .filter(|doc| files.iter().any(|file| file == doc))
    {
        let text = fs::read_to_string(root.join(doc))?;
        violations.extend(unresolved(doc, &text, true, &names, &files));
    }
    for file in &files {
        // This file's tests cite sections on purpose.
        if file == THIS_FILE
            || extension(file) == "md"
            || !SOURCE_EXTENSIONS.contains(&extension(file))
        {
            continue;
        }
        let Some(text) = text_of(root, file)? else {
            continue;
        };
        violations.extend(citation_violations(file, &text, &page_anchors));
    }
    violations.sort();
    violations.dedup();
    Ok(violations)
}

#[test]
fn anchors_follow_github_headings() {
    let page = "# Title\n\n## Window content\n\n## The `app.json` format\n\n\
                ## [Putting back](Actions.md#putting-back)\n\n```sh\n# not a heading\n```\n\n## Window content\n";
    let found = anchors(page);
    for expected in [
        "title",
        "window-content",
        "the-appjson-format",
        "putting-back",
        "window-content-1",
    ] {
        assert!(found.contains(expected), "{expected}: {found:?}");
    }
    assert!(!found.contains("not-a-heading"));
}

#[test]
fn reads_symbols_and_paths_but_not_prose_words() {
    for symbol in [
        "lostText",
        "OWNER_GRACE",
        "Lifecycle::scan",
        "run()",
        "save_value",
    ] {
        assert!(symbol_segments(symbol).is_some(), "{symbol}");
    }
    for prose in ["Idle", "none", "app.json", "Ctrl+F", "ID"] {
        assert!(symbol_segments(prose).is_none(), "{prose}");
    }
    assert_eq!(cited_path("./lib/flow.ts"), Some("lib/flow.ts"));
    for not_a_path in [
        "crates/*/src/win.rs",
        "target/dist/app.exe",
        "%APPDATA%/x.json",
    ] {
        assert_eq!(cited_path(not_a_path), None, "{not_a_path}");
    }
}

#[test]
fn reports_a_renamed_symbol_a_missing_file_and_a_missing_section() {
    let names: BTreeSet<String> = ["heldInAll", "flow"].map(str::to_owned).into();
    let files = vec!["apps/setup/src/lib/flow.ts".to_owned()];
    let doc = "The question names both losses (`lostText`, `heldInAll`), from\n\
               `lib/flow.ts` and `lib/gone.ts`, as `Idle` says. A span may `wrap\n\
               across` lines, as `gone_name` does not.\n\n```ts\nconst stale = `nope`;\n```\n";
    let found = unresolved("wiki/Page.md", doc, true, &names, &files);
    assert_eq!(found.len(), 3, "{found:?}");
    for expected in ["`lostText`", "`lib/gone.ts`", "`gone_name`"] {
        assert!(
            found.iter().any(|violation| violation.contains(expected)),
            "{expected}: {found:?}"
        );
    }

    let cited = section_citations(
        "// See wiki/Setup-app.md#drafts and (wiki/Actions.md#putting-back), not Rules.md#a,\n\
         // https://github.com/a/b/blob/main/wiki/Home.md#b, or <https://c.d/README.md#e>.",
    );
    assert_eq!(
        cited,
        [("Setup-app", "drafts"), ("Actions", "putting-back")]
    );
    let page_anchors: BTreeMap<String, BTreeSet<String>> =
        [("Setup-app.md".to_owned(), ["drafts".to_owned()].into())].into();
    let found = citation_violations(
        "src/lib.rs",
        "// wiki/Setup-app.md#drafts, wiki/Setup-app.md#gone, and wiki/Setup-ap.md#drafts",
        &page_anchors,
    );
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found
            .iter()
            .any(|violation| violation.contains("Setup-app.md#gone, a section"))
    );
    assert!(
        found
            .iter()
            .any(|violation| violation.contains("no wiki page is named Setup-ap.md"))
    );
}

#[test]
fn project_docs_cite_code_that_exists() {
    let violations =
        doc_reference_violations(&project_root()).expect("project files should be readable");
    assert!(
        violations.is_empty(),
        "docs cite code that does not exist; each violation names its fix:\n{}",
        violations.join("\n")
    );
}
