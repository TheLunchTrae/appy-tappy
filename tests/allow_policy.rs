//! Executable contract for the first-party Rust source policy: suppression
//! attributes, expectation scope, assertions outside test code, workspace
//! lint inheritance, and where unsafe code may appear.

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::io;
use std::mem;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::str::FromStr;

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
use syn::{Expr, Lit, Meta, Token};

/// The denied restriction lints whose findings are panic sites in
/// expressions. A module-wide expectation of one silences every such site in
/// the module.
const PANIC_LINTS: [&str; 10] = [
    "clippy::arithmetic_side_effects",
    "clippy::exit",
    "clippy::expect_used",
    "clippy::indexing_slicing",
    "clippy::panic",
    "clippy::string_slice",
    "clippy::todo",
    "clippy::unimplemented",
    "clippy::unreachable",
    "clippy::unwrap_used",
];

/// Assertion macros that stay in release builds; `debug_assert!` and its
/// variants are not among them.
const ASSERTION_MACROS: [&str; 3] = ["assert", "assert_eq", "assert_ne"];

/// An attribute in a token stream.
struct Attribute {
    tokens: TokenStream,
    meta: Option<Meta>,
}

fn allow_policy_violation_count(source: &str) -> Result<usize, String> {
    let groups = lint_groups()?;
    let tokens = TokenStream::from_str(source).map_err(|error| error.to_string())?;
    Ok(allow_violations_in_tokens(&tokens, &groups))
}

fn allow_violations_in_tokens(tokens: &TokenStream, groups: &BTreeSet<String>) -> usize {
    let token_trees: Vec<TokenTree> = tokens.clone().into_iter().collect();
    let mut count = 0_usize;

    for (index, token) in token_trees.iter().enumerate() {
        if let TokenTree::Group(group) = token {
            count = count.saturating_add(allow_violations_in_tokens(&group.stream(), groups));
        }

        let Some(attribute) = attribute_at(&token_trees, index) else {
            continue;
        };
        let attribute_tokens: Vec<_> = attribute.tokens.clone().into_iter().collect();
        let fixed_doc_value = matches!(
            attribute_tokens.as_slice(),
            [TokenTree::Ident(name), TokenTree::Punct(equals), ..]
                if ident_is_name(name, "doc") && equals.as_char() == '='
        );
        if (contains_macro_metavariable(&attribute.tokens) && !fixed_doc_value)
            || attribute.meta.is_some_and(|meta| {
                meta_contains(&meta, |meta| {
                    path_is_ident(meta.path(), "allow") || is_broad_expectation(meta, groups)
                })
            })
        {
            count = count.saturating_add(1);
        }
    }

    count
}

fn contains_macro_metavariable(tokens: &TokenStream) -> bool {
    tokens.clone().into_iter().any(|token| match token {
        TokenTree::Punct(punctuation) => punctuation.as_char() == '$',
        TokenTree::Group(group) => contains_macro_metavariable(&group.stream()),
        _ => false,
    })
}

enum SourceReference {
    LiteralInclude(String),
    OpaqueInclude,
    CustomModulePath,
}

fn source_references(tokens: &TokenStream) -> Vec<SourceReference> {
    let token_trees: Vec<TokenTree> = tokens.clone().into_iter().collect();
    let mut references = Vec::new();

    for (index, token) in token_trees.iter().enumerate() {
        if let TokenTree::Group(group) = token {
            references.extend(source_references(&group.stream()));
        }

        let previous = index
            .checked_sub(1)
            .and_then(|previous| token_trees.get(previous));
        if let TokenTree::Ident(identifier) = token
            && ident_is_name(identifier, "include")
            && is_punct(token_trees.get(index.saturating_add(1)), '!')
            && !is_punct(previous, '$')
        {
            references.push(match token_trees.get(index.saturating_add(2)) {
                Some(TokenTree::Group(arguments)) => literal_include_reference(arguments),
                _ => SourceReference::OpaqueInclude,
            });
        }

        if attribute_at(&token_trees, index)
            .and_then(|attribute| attribute.meta)
            .is_some_and(|meta| meta_contains(&meta, is_path_attribute))
        {
            references.push(SourceReference::CustomModulePath);
        }
    }

    references
}

fn literal_include_reference(arguments: &proc_macro2::Group) -> SourceReference {
    let Ok(expressions) =
        Punctuated::<Expr, Token![,]>::parse_terminated.parse2(arguments.stream())
    else {
        return SourceReference::OpaqueInclude;
    };
    if expressions.len() == 1
        && let Some(Expr::Lit(expression)) = expressions.first()
        && let Lit::Str(path) = &expression.lit
    {
        return SourceReference::LiteralInclude(path.value());
    }
    SourceReference::OpaqueInclude
}

fn ident_is_name(identifier: &proc_macro2::Ident, expected: &str) -> bool {
    plain_name(identifier) == expected
}

/// An identifier's name without the `r#` of a raw one.
fn plain_name(identifier: &proc_macro2::Ident) -> String {
    let name = identifier.to_string();
    name.strip_prefix("r#").unwrap_or(&name).to_owned()
}

/// Matches an attribute directly or nested at any depth in `cfg_attr`.
fn meta_contains(meta: &Meta, matches: impl Fn(&Meta) -> bool + Copy) -> bool {
    if matches(meta) {
        return true;
    }
    let Meta::List(list) = meta else {
        return false;
    };
    if !path_is_ident(&list.path, "cfg_attr") {
        return false;
    }

    // Skip the predicate as raw tokens: `true` and `false` are not `Meta`.
    let attributes: TokenStream = list
        .tokens
        .clone()
        .into_iter()
        .skip_while(|token| !matches!(token, TokenTree::Punct(comma) if comma.as_char() == ','))
        .skip(1)
        .collect();
    Punctuated::<Meta, Token![,]>::parse_terminated
        .parse2(attributes)
        .is_ok_and(|metas| metas.iter().any(|meta| meta_contains(meta, matches)))
}

/// An expectation must name one lint that is not one of the toolchain's
/// lint `groups`.
fn is_broad_expectation(meta: &Meta, groups: &BTreeSet<String>) -> bool {
    let lints = expected_lints(meta);
    lints.len() > 1 || lints.iter().any(|lint| groups.contains(lint))
}

/// The lint groups of the pinned toolchain, as `clippy-driver`, which lists
/// rustc's too, and `rustdoc` list them with `-W help`. An expectation on a
/// group silences every lint in it. Clippy still accepts `clippy::all`, the old
/// name of `clippy::default`, but no longer lists it.
fn lint_groups() -> Result<BTreeSet<String>, String> {
    let mut groups = BTreeSet::from(["clippy::all".to_owned()]);
    for tool in ["clippy-driver", "rustdoc"] {
        let output = Command::new(tool)
            .args(["-W", "help"])
            .current_dir(project_root())
            .output()
            .map_err(|error| format!("cannot run {tool}: {error}"))?;
        if !output.status.success() {
            return Err(format!(
                "{tool} -W help failed: {}",
                String::from_utf8_lossy(&output.stderr)
            ));
        }
        groups.extend(lint_group_names(&String::from_utf8_lossy(&output.stdout)));
    }
    Ok(groups)
}

fn expects_arithmetic(meta: &Meta) -> bool {
    expected_lints(meta)
        .iter()
        .any(|lint| lint == "clippy::arithmetic_side_effects")
}

/// The lints an `expect` attribute names; empty for any other attribute.
fn expected_lints(meta: &Meta) -> Vec<String> {
    let Meta::List(list) = meta else {
        return Vec::new();
    };
    if !path_is_ident(&list.path, "expect") {
        return Vec::new();
    }
    Punctuated::<Meta, Token![,]>::parse_terminated
        .parse2(list.tokens.clone())
        .map_or_default(|arguments| {
            arguments
                .iter()
                .filter_map(|argument| match argument {
                    Meta::Path(path) => Some(lint_name(path)),
                    Meta::List(_) | Meta::NameValue(_) => None,
                })
                .collect()
        })
}

fn lint_name(path: &syn::Path) -> String {
    path.segments
        .iter()
        .map(|segment| plain_name(&segment.ident))
        .collect::<Vec<_>>()
        .join("::")
}

fn is_expectation(meta: &Meta) -> bool {
    path_is_ident(meta.path(), "expect")
}

fn expects_panic_lint(meta: &Meta) -> bool {
    expected_lints(meta)
        .iter()
        .any(|lint| PANIC_LINTS.contains(&lint.as_str()))
}

/// `#[test]`, a test attribute such as `#[tokio::test]`, or a `cfg` that
/// requires `test`.
fn marks_test(meta: &Meta) -> bool {
    if meta
        .path()
        .segments
        .last()
        .is_some_and(|segment| ident_is_name(&segment.ident, "test"))
    {
        return true;
    }
    let Meta::List(list) = meta else {
        return false;
    };
    path_is_ident(&list.path, "cfg")
        && syn::parse2::<Meta>(list.tokens.clone())
            .is_ok_and(|predicate| cfg_requires_test(&predicate))
}

fn cfg_requires_test(predicate: &Meta) -> bool {
    match predicate {
        Meta::Path(path) => path_is_ident(path, "test"),
        Meta::List(list) if path_is_ident(&list.path, "all") => {
            Punctuated::<Meta, Token![,]>::parse_terminated
                .parse2(list.tokens.clone())
                .is_ok_and(|predicates| predicates.iter().any(cfg_requires_test))
        },
        Meta::List(_) | Meta::NameValue(_) => false,
    }
}

/// The rules that must tell test code from the rest, over one source file:
/// how wide an expectation may reach, and where assertions may stand.
struct ModuleWalk<'walk> {
    file: PathBuf,
    /// Where `mod name;` finds `name.rs` or `name/mod.rs`.
    modules: PathBuf,
    /// Inside a Cargo test target, an item under a `cfg` that requires `test`,
    /// or a function with a `test` attribute.
    test: bool,
    violations: &'walk mut Vec<String>,
}

/// Walks `file` and the files its modules name. Its inner attributes cover the
/// whole file, where `too_wide` says which one non-test code may not have.
fn walk_file(
    file: PathBuf,
    modules: PathBuf,
    test: bool,
    too_wide: fn(&Meta) -> bool,
    violations: &mut Vec<String>,
) {
    let parsed = fs::read_to_string(&file)
        .map_err(|error| error.to_string())
        .and_then(|source| syn::parse_file(&source).map_err(|error| error.to_string()));
    let mut walk = ModuleWalk {
        file,
        modules,
        test,
        violations,
    };
    match parsed {
        Ok(tree) => walk.scope(&tree.attrs, too_wide, |walk| visit::visit_file(walk, &tree)),
        Err(error) => walk.report(&format!("cannot be parsed: {error}")),
    }
}

impl ModuleWalk<'_> {
    fn report(&mut self, problem: &str) {
        self.violations
            .push(format!("{} {problem}", self.file.display()));
    }

    /// Visits code under `attributes`, which can mark it as test code.
    fn code(&mut self, attributes: &[syn::Attribute], visit: impl FnOnce(&mut Self)) {
        let outside = self.test;
        self.test |= attributes
            .iter()
            .any(|attribute| marks_test(&attribute.meta));
        visit(self);
        self.test = outside;
    }

    /// Visits code that spans many functions, whose `attributes` must hold no
    /// expectation that is too wide for it.
    fn scope(
        &mut self,
        attributes: &[syn::Attribute],
        too_wide: fn(&Meta) -> bool,
        visit: impl FnOnce(&mut Self),
    ) {
        self.code(attributes, |walk| {
            let too_wide = if walk.test {
                expects_arithmetic
            } else {
                too_wide
            };
            if attributes
                .iter()
                .any(|attribute| meta_contains(&attribute.meta, too_wide))
            {
                walk.report("expects a lint across a whole crate, module, impl, or trait; put each expectation on the smallest enclosing statement or item, and use checked_ methods for test arithmetic");
            }
            visit(walk);
        });
    }
}

impl<'ast> Visit<'ast> for ModuleWalk<'_> {
    fn visit_item_mod(&mut self, module: &'ast syn::ItemMod) {
        self.scope(&module.attrs, expects_panic_lint, |walk| {
            let name = plain_name(&module.ident);
            let modules = walk.modules.join(&name);
            if module.content.is_some() {
                let outside = mem::replace(&mut walk.modules, modules);
                visit::visit_item_mod(walk, module);
                walk.modules = outside;
                return;
            }
            let candidates = [
                walk.modules.join(format!("{name}.rs")),
                modules.join("mod.rs"),
            ];
            match candidates.into_iter().find(|file| file.is_file()) {
                Some(file) => walk_file(
                    file,
                    modules,
                    walk.test,
                    expects_panic_lint,
                    walk.violations,
                ),
                None => walk.report(&format!(
                    "declares `mod {name};`, whose file the policy scanner cannot find; keep it at {name}.rs or {name}/mod.rs"
                )),
            }
        });
    }

    fn visit_item_impl(&mut self, block: &'ast syn::ItemImpl) {
        self.scope(&block.attrs, expects_panic_lint, |walk| {
            visit::visit_item_impl(walk, block);
        });
    }

    fn visit_item_trait(&mut self, block: &'ast syn::ItemTrait) {
        self.scope(&block.attrs, expects_panic_lint, |walk| {
            visit::visit_item_trait(walk, block);
        });
    }

    fn visit_item_fn(&mut self, function: &'ast syn::ItemFn) {
        self.code(&function.attrs, |walk| visit::visit_item_fn(walk, function));
    }

    fn visit_impl_item_fn(&mut self, function: &'ast syn::ImplItemFn) {
        self.code(&function.attrs, |walk| {
            visit::visit_impl_item_fn(walk, function);
        });
    }

    // Constants run at compile time, where an assertion fails the build.
    fn visit_item_const(&mut self, _: &'ast syn::ItemConst) {}

    fn visit_impl_item_const(&mut self, _: &'ast syn::ImplItemConst) {}

    fn visit_expr_const(&mut self, _: &'ast syn::ExprConst) {}

    fn visit_macro(&mut self, call: &'ast syn::Macro) {
        if let Some(segment) = call.path.segments.last()
            && ASSERTION_MACROS.contains(&plain_name(&segment.ident).as_str())
            && !self.test
        {
            self.report(
                "calls assert!, assert_eq!, or assert_ne! outside test code; return a typed error instead",
            );
        }
    }
}

fn is_punct(token: Option<&TokenTree>, character: char) -> bool {
    matches!(token, Some(TokenTree::Punct(punctuation)) if punctuation.as_char() == character)
}

fn is_path_attribute(meta: &Meta) -> bool {
    path_is_ident(meta.path(), "path")
}

fn attribute_at(trees: &[TokenTree], index: usize) -> Option<Attribute> {
    if !is_punct(trees.get(index), '#') {
        return None;
    }
    let inner = is_punct(trees.get(index.saturating_add(1)), '!');
    match trees.get(index.saturating_add(if inner { 2 } else { 1 })) {
        Some(TokenTree::Group(group)) if group.delimiter() == Delimiter::Bracket => {
            Some(Attribute {
                tokens: group.stream(),
                meta: syn::parse2(group.stream()).ok(),
            })
        },
        _ => None,
    }
}

fn path_is_ident(path: &syn::Path, expected: &str) -> bool {
    path.leading_colon.is_none()
        && path.segments.len() == 1
        && path
            .segments
            .first()
            .is_some_and(|segment| ident_is_name(&segment.ident, expected))
}

/// Directories the walk skips wherever they are: Git's own, and installed
/// JavaScript packages. It also skips each directory that holds a
/// `CACHEDIR.TAG`, as every Cargo build directory does, whatever its name.
const SKIPPED_DIRECTORIES: [&str; 2] = [".git", "node_modules"];

/// Directories the walk skips beside a Cargo manifest: build and mutation
/// output, and vendored dependencies. A source module may take one of these
/// names elsewhere.
const PACKAGE_OUTPUT_DIRECTORIES: [&str; 4] =
    ["mutants.out", "mutants.out.old", "target", "vendor"];

/// The Rust sources and Cargo manifests under `directory`. The walk follows
/// no symlink, and reports one, since what it names may be outside the scan.
fn walk_project(
    directory: &Path,
    sources: &mut Vec<PathBuf>,
    manifests: &mut Vec<PathBuf>,
    violations: &mut Vec<String>,
) -> io::Result<()> {
    let package = directory.join("Cargo.toml").is_file();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        let kind = entry.file_type()?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if kind.is_symlink() {
            violations.push(format!(
                "{} is a symlink; the policy scanner follows none, so keep sources in the tree",
                path.display()
            ));
        } else if kind.is_dir() {
            let skipped = SKIPPED_DIRECTORIES.contains(&name.as_ref())
                || path.join("CACHEDIR.TAG").is_file()
                || (package && PACKAGE_OUTPUT_DIRECTORIES.contains(&name.as_ref()));
            if !skipped {
                walk_project(&path, sources, manifests, violations)?;
            }
        } else if name == "Cargo.toml" {
            manifests.push(path);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            sources.push(path);
        }
    }
    Ok(())
}

/// Whether the source at `path` in its package is a crate root by Cargo's
/// conventions, and if so whether its crate is a test target.
fn crate_root_is_test(path: &Path) -> Option<bool> {
    let parts: Vec<&str> = path
        .iter()
        .map(|part| part.to_str())
        .collect::<Option<_>>()?;
    match parts.as_slice() {
        ["tests", _] | ["tests", _, "main.rs"] => Some(true),
        ["build.rs"]
        | ["src", "lib.rs" | "main.rs"]
        | ["src", "bin", _]
        | ["src", "bin", _, "main.rs"]
        | ["examples" | "benches", _]
        | ["examples" | "benches", _, "main.rs"] => Some(false),
        _ => None,
    }
}

/// What a package manifest breaks: it must inherit the workspace lints.
fn manifest_violations(manifest_path: &Path, violations: &mut Vec<String>) -> io::Result<()> {
    let source = fs::read_to_string(manifest_path)?;
    let manifest = match source.parse::<toml::Table>() {
        Ok(manifest) => manifest,
        Err(error) => {
            violations.push(format!(
                "{} is not valid TOML: {error}",
                manifest_path.display()
            ));
            return Ok(());
        },
    };
    if !manifest.contains_key("package") {
        return Ok(());
    }
    let inherits_lints = manifest
        .get("lints")
        .and_then(|lints| lints.get("workspace"))
        .and_then(toml::Value::as_bool)
        == Some(true);
    if !inherits_lints {
        violations.push(format!(
            "{} must declare [lints] workspace = true",
            manifest_path.display()
        ));
    }
    Ok(())
}

fn project_policy_violations(root: &Path) -> io::Result<Vec<String>> {
    let groups = lint_groups().map_err(io::Error::other)?;
    let mut sources = Vec::new();
    let mut manifests = Vec::new();
    let mut violations = Vec::new();
    walk_project(root, &mut sources, &mut manifests, &mut violations)?;
    sources.sort();
    manifests.sort();

    let mut visited = BTreeSet::new();
    for source in &sources {
        scan_source_file(source, root, &groups, &mut visited, &mut violations)?;
    }
    for manifest in &manifests {
        manifest_violations(manifest, &mut violations)?;
        let Some(package) = manifest.parent() else {
            continue;
        };
        for source in &sources {
            if let Some(directory) = source.parent()
                && let Ok(path) = source.strip_prefix(package)
                && let Some(test) = crate_root_is_test(path)
            {
                walk_file(
                    source.clone(),
                    directory.to_path_buf(),
                    test,
                    is_expectation,
                    &mut violations,
                );
            }
        }
    }
    violations.sort();
    Ok(violations)
}

/// Scans one source file, and each file its literal `include!`s name, which
/// Rust resolves beside the including file.
fn scan_source_file(
    source_path: &Path,
    root: &Path,
    groups: &BTreeSet<String>,
    visited: &mut BTreeSet<PathBuf>,
    violations: &mut Vec<String>,
) -> io::Result<()> {
    if !source_path.starts_with(root) || !source_path.is_file() {
        violations.push(format!(
            "{} is included but is not a file in the project",
            source_path.display()
        ));
        return Ok(());
    }
    if !visited.insert(source_path.to_path_buf()) {
        return Ok(());
    }
    let source = fs::read_to_string(source_path)?;
    let tokens = match TokenStream::from_str(&source) {
        Ok(tokens) => tokens,
        Err(error) => {
            violations.push(format!(
                "{} is not tokenizable Rust source: {error}",
                source_path.display()
            ));
            return Ok(());
        },
    };

    let count = allow_violations_in_tokens(&tokens, groups);
    if count != 0 {
        violations.push(format!(
            "{} has #[allow] attributes, broad #[expect] attributes, or attributes forwarded from macro metavariables ({count}); use one lint in a reasoned #[expect] on the smallest enclosing statement or item",
            source_path.display()
        ));
    }

    for reference in source_references(&tokens) {
        match reference {
            SourceReference::LiteralInclude(relative_path) => {
                let Some(directory) = source_path.parent() else {
                    continue;
                };
                let included = normalized(&directory.join(relative_path));
                scan_source_file(&included, root, groups, visited, violations)?;
            }
            SourceReference::OpaqueInclude => violations.push(format!(
                "{} uses a non-literal include!; use a project-relative string literal so the policy scanner can inspect the compiler input",
                source_path.display()
            )),
            SourceReference::CustomModulePath => violations.push(format!(
                "{} uses #[path]; use conventional mod file layout so the policy scanner can enumerate every compiler input",
                source_path.display()
            )),
        }
    }
    Ok(())
}

/// The packages, as `/`-separated paths from the project root, whose Windows
/// adapters call Win32 APIs. Only each one's `src/win.rs` module and its
/// submodules may hold unsafe code; the owner approves any other.
const UNSAFE_PACKAGES: [&str; 3] = ["crates/actions", "crates/platform", "crates/sources"];

/// The first-party sources outside the Windows adapters that hold the
/// `unsafe` keyword.
fn unsafe_policy_violations(root: &Path) -> io::Result<Vec<String>> {
    let mut sources = Vec::new();
    let mut manifests = Vec::new();
    // `project_policy_violations` reports the symlinks this walk finds.
    let mut symlinks = Vec::new();
    walk_project(root, &mut sources, &mut manifests, &mut symlinks)?;
    let adapters: Vec<PathBuf> = UNSAFE_PACKAGES
        .iter()
        .map(|package| root.join(Path::new(package)).join("src"))
        .collect();
    let mut violations = Vec::new();
    for source in &sources {
        // `project_policy_violations` reports a source that does not
        // tokenize.
        let Ok(tokens) = TokenStream::from_str(&fs::read_to_string(source)?) else {
            continue;
        };
        let in_adapter = adapters.iter().any(|src| {
            source.starts_with(src.join("win")) || source.as_path() == src.join("win.rs")
        });
        if holds_unsafe(&tokens) && !in_adapter {
            violations.push(format!(
                "{} holds unsafe code; only the src/win.rs modules of {} may, and widening that needs the owner's approval",
                source.display(),
                UNSAFE_PACKAGES.join(", ")
            ));
        }
    }
    violations.sort();
    Ok(violations)
}

/// Whether `tokens` hold the `unsafe` keyword: an unsafe block, function,
/// trait, `impl`, or attribute. Comments and literals are not tokens.
fn holds_unsafe(tokens: &TokenStream) -> bool {
    tokens.clone().into_iter().any(|token| match token {
        TokenTree::Ident(identifier) => identifier == "unsafe",
        TokenTree::Group(group) => holds_unsafe(&group.stream()),
        TokenTree::Punct(_) | TokenTree::Literal(_) => false,
    })
}

/// `path` with each `.` and each `..` that follows a name folded away, as
/// the compiler reads an include path, without touching the disk.
fn normalized(path: &Path) -> PathBuf {
    let mut folded = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {},
            Component::ParentDir if folded.file_name().is_some() => {
                folded.pop();
            },
            other => folded.push(other),
        }
    }
    folded
}

#[test]
fn accepts_fixed_documentation_attributes_with_macro_values() {
    let source = r#"
        macro_rules! documented {
            ($description:literal) => {
                #[doc = $description]
                pub struct Item;
            };
        }
        documented!("A documented item.");
        "#;
    assert_eq!(
        allow_policy_violation_count(source).expect("valid Rust tokens"),
        0
    );
}

#[test]
fn requires_lint_inheritance_for_root_and_nested_workspace_packages() {
    let root = policy_fixture_root("workspace-lints").expect("fixture root should be creatable");
    fs::create_dir_all(root.join("src")).expect("root sources should be creatable");
    fs::create_dir_all(root.join("member/src")).expect("member sources should be creatable");
    let root_manifest = r#"
        [package]
        name = "root-package"
        version = "0.1.0"
        edition = "2024"
        [workspace]
        members = ["member"]
        [workspace.lints.rust]
        unsafe_code = "forbid"
        "#;
    let member_manifest = r#"
        [package]
        name = "member-package"
        version = "0.1.0"
        edition = "2024"
        "#;
    fs::write(root.join("src/lib.rs"), "").expect("root source should be writable");
    fs::write(root.join("member/src/lib.rs"), "").expect("member source should be writable");
    fs::write(root.join("Cargo.toml"), root_manifest).expect("root manifest should be writable");
    fs::write(root.join("member/Cargo.toml"), member_manifest)
        .expect("member manifest should be writable");

    let violations = project_policy_violations(&root).expect("workspace should be readable");
    assert_eq!(violations.len(), 2, "{violations:?}");
    assert!(
        violations
            .iter()
            .all(|violation| violation.contains("[lints] workspace = true"))
    );

    for (manifest, source) in [
        ("Cargo.toml", root_manifest),
        ("member/Cargo.toml", member_manifest),
    ] {
        fs::write(
            root.join(manifest),
            format!("{source}\n[lints]\nworkspace = true\n"),
        )
        .expect("lint inheritance should be writable");
    }
    let violations = project_policy_violations(&root).expect("workspace should be readable");
    assert!(violations.is_empty(), "{violations:?}");
}

#[test]
fn rejects_crate_inner_allow_with_a_reason() {
    let source = "#![allow(clippy::unwrap_used, reason = \"claimed exception\")]\nfn main() {}";
    assert_eq!(
        allow_policy_violation_count(source).expect("valid Rust tokens"),
        1
    );
}

#[test]
fn rejects_expectations_naming_several_lints() {
    let source = r#"
        #[expect(clippy::unwrap_used, clippy::indexing_slicing, reason = "claimed exception")]
        fn direct() {}

        #[cfg_attr(test, expect(dead_code, unused_variables, reason = "claimed exception"))]
        fn conditional() {}
        "#;
    assert_eq!(
        allow_policy_violation_count(source).expect("valid Rust tokens"),
        2
    );
}

#[test]
fn rejects_expectations_naming_lint_groups() {
    let source = r#"
        #![expect(warnings, reason = "claimed exception")]

        #[expect(clippy::pedantic, reason = "claimed exception")]
        fn clippy_group() {}

        #[expect(clippy::all, reason = "claimed exception")]
        fn renamed_clippy_group() {}

        #[cfg_attr(test, expect(rust_2018_idioms, reason = "claimed exception"))]
        fn rustc_group() {}

        #[expect(rustdoc::all, reason = "claimed exception")]
        fn rustdoc_group() {}
        "#;
    assert_eq!(
        allow_policy_violation_count(source).expect("valid Rust tokens"),
        5
    );
}

#[test]
fn accepts_single_lint_reasoned_expectations() {
    let source = r#"
        #[expect(clippy::unwrap_used, reason = "the parser accepted this input")]
        fn direct() {}

        #[cfg_attr(test, expect(dead_code, reason = "only tests call this"))]
        fn conditional() {}

        #[expect(rust_2024_prelude_collisions, reason = "an edition lint, not its group")]
        fn edition_lint() {}

        mod module {
            #[expect(clippy::module_inception, reason = "Clippy reports the module itself")]
            mod module {}
        }
        "#;
    assert_eq!(
        allow_policy_violation_count(source).expect("valid Rust tokens"),
        0
    );
}

/// Reads the name column of each `Lint groups` table in `-W help` output.
fn lint_group_names(help: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut in_groups = false;
    let mut in_table = false;
    for line in help.lines().map(str::trim) {
        if line.starts_with("Lint groups") {
            in_groups = true;
            in_table = false;
        } else if in_groups && line.starts_with("----") {
            in_table = true;
        } else if in_table {
            if let Some(name) = line.split_whitespace().next() {
                names.push(name.replace('-', "_"));
            } else {
                in_groups = false;
                in_table = false;
            }
        }
    }
    names
}

/// Files of a fixture package, each with the problem its source has, which is
/// empty for one that keeps the policy.
const MODULE_FIXTURES: [(&str, &str, &str); 23] = [
    (
        "src/lib.rs",
        "#![cfg_attr(true, expect(dead_code, reason = \"\"))]
        mod asserts;
        mod exempt;
        mod inline { mod deeper; }
        mod lost;
        mod wide_arithmetic;
        mod wide_file;
        mod wide_impl;
        mod wide_mod;
        mod wide_trait;
        #[cfg(all(unix, test))] mod tests;",
        "expects a lint across",
    ),
    ("src/main.rs", WIDE, "expects a lint across"),
    ("src/bin/tool.rs", WIDE, "expects a lint across"),
    ("src/bin/other/main.rs", WIDE, "expects a lint across"),
    ("examples/demo.rs", WIDE, "expects a lint across"),
    ("benches/speed.rs", WIDE, "expects a lint across"),
    ("build.rs", WIDE, "expects a lint across"),
    (
        "src/asserts.rs",
        "fn f() { if true { std::assert!(true) } }",
        "calls assert!",
    ),
    (
        "src/exempt.rs",
        "#![expect(dead_code, reason = \"no panic lint\")]
        const _: () = assert!(true);
        struct S;
        impl S {
            const N: u8 = { assert!(true); 1 };
            #[expect(clippy::unwrap_used, reason = \"\")]
            fn f() { const { assert!(true) }; debug_assert!(true); }
            #[cfg(test)]
            fn t() { assert!(true); }
        }
        #[tokio::test]
        async fn t() { assert_eq!(1, 1); }
        #[cfg(test)]
        impl S { #![expect(clippy::unwrap_used, reason = \"\")] }",
        "",
    ),
    (
        "src/inline/deeper.rs",
        "fn f() { assert_ne!(1, 2); }",
        "calls assert!",
    ),
    (
        "src/lost/mod.rs",
        "#[cfg(any(test, unix))] mod r#gone;",
        "declares `mod gone;`",
    ),
    (
        "src/wide_arithmetic.rs",
        "#[cfg(test)] mod t { #![expect(clippy::arithmetic_side_effects, reason = \"\")] }",
        "expects a lint across",
    ),
    ("src/wide_file.rs", WIDE, "expects a lint across"),
    (
        "src/wide_impl.rs",
        "struct S; #[expect(clippy::panic, reason = \"\")] impl S {}",
        "expects a lint across",
    ),
    (
        "src/wide_mod.rs",
        "#[expect(clippy::exit, reason = \"\")] mod m {}",
        "expects a lint across",
    ),
    (
        "src/wide_trait.rs",
        "trait T { #![expect(clippy::todo, reason = \"\")] }",
        "expects a lint across",
    ),
    ("src/tests.rs", "fn helper() { assert!(true); }", ""),
    (
        "tests/integration.rs",
        "#![expect(clippy::unwrap_used, reason = \"\")] mod common;",
        "",
    ),
    ("tests/common/mod.rs", "fn helper() { assert!(true); }", ""),
    ("tests/suite/main.rs", "fn helper() { assert!(true); }", ""),
    (
        "tests/arithmetic.rs",
        "#![expect(clippy::arithmetic_side_effects, reason = \"\")]",
        "expects a lint across",
    ),
    ("tests/syntax.rs", "fn 1() {}", "cannot be parsed"),
    ("fixtures/unused.rs", "fn f() { assert!(true); }", ""),
];

const WIDE: &str = "#![expect(clippy::unwrap_used, reason = \"claimed exception\")]";

#[test]
fn rejects_wide_expectations_and_assertions_outside_test_code() {
    let files = MODULE_FIXTURES.map(|(path, source, _)| (path, source));
    let violations =
        fixture_violations("modules", &files).expect("fixture project should be readable");
    let broken = MODULE_FIXTURES
        .iter()
        .filter(|(_, _, problem)| !problem.is_empty());
    assert_eq!(violations.len(), broken.clone().count(), "{violations:#?}");
    for (path, _, problem) in broken {
        assert!(
            violations
                .iter()
                .any(|violation| names_file(violation, path) && violation.contains(problem)),
            "{path}: {violations:#?}"
        );
    }
}

#[test]
fn rejects_policy_attributes_behind_boolean_cfg_attr_predicates() {
    let source = r#"
        #[cfg_attr(true, allow(dead_code))]
        fn allowed() {}

        #[cfg_attr(true, expect(clippy::unwrap_used, clippy::indexing_slicing, reason = "claimed exception"))]
        fn several() {}

        #[cfg_attr(true, cfg_attr(false, expect(clippy::pedantic, reason = "claimed exception")))]
        fn group() {}
        "#;
    assert_eq!(
        allow_policy_violation_count(source).expect("valid Rust tokens"),
        3
    );
    let module = "#[cfg_attr(true, path = \"payload.inc\")] mod payload;";
    assert_eq!(
        source_references(&TokenStream::from_str(module).expect("valid Rust tokens")).len(),
        1
    );
}

#[test]
fn rejects_raw_identifier_allow() {
    let source = "#![r#allow(dead_code)]\nfn main() {}";
    assert_eq!(
        allow_policy_violation_count(source).expect("valid Rust tokens"),
        1
    );
}

#[test]
fn rejects_multiline_and_cfg_attr_allows() {
    let source = r"
        #[
            allow(dead_code)
        ]
        fn direct() {}

        #[cfg_attr(unix, cfg_attr(test, allow(clippy::unwrap_used)))]
        fn conditional() {}
        ";
    assert_eq!(
        allow_policy_violation_count(source).expect("valid Rust tokens"),
        2
    );
}

#[test]
fn rejects_raw_identifier_cfg_attr_with_nested_allow() {
    let source = "#[r#cfg_attr(unix, cfg_attr(test, r#allow(dead_code)))]\nfn conditional() {}";
    assert_eq!(
        allow_policy_violation_count(source).expect("valid Rust tokens"),
        1
    );
}

#[test]
fn rejects_allow_generated_inside_a_macro_body() {
    let source = "macro_rules! generated { () => { #[allow(dead_code)] fn hidden() {} }; }";
    assert_eq!(
        allow_policy_violation_count(source).expect("valid Rust tokens"),
        1
    );
}

#[test]
fn rejects_macro_attribute_forwarding_metavariables() {
    let source = r"
        macro_rules! meta_attr { ($attribute:meta) => { #[$attribute] struct Meta; }; }
        macro_rules! ident_attr { ($attribute:ident) => { #[$attribute] struct Ident; }; }
        macro_rules! tt_attr { ($attribute:tt) => { #[$attribute] struct TokenTree; }; }
        ";
    assert_eq!(
        allow_policy_violation_count(source).expect("valid Rust tokens"),
        3
    );
}

#[test]
fn rejects_semicolon_wrapped_allow_forwarding() {
    let source = r"
        macro_rules! with_attr { ($attribute:meta;) => { #[$attribute] struct Generated; }; }
        with_attr!(allow(dead_code););
        ";
    assert_eq!(
        allow_policy_violation_count(source).expect("valid Rust tokens"),
        1
    );
}

#[test]
fn rejects_repeated_and_cfg_attr_metavariable_emission() {
    let source = r"
        macro_rules! repeated { ($($attribute:meta),*) => { $(#[$attribute] struct Generated;)* }; }
        macro_rules! conditional { ($attribute:meta) => { #[cfg_attr(test, $attribute)] struct Conditional; }; }
        ";
    assert_eq!(
        allow_policy_violation_count(source).expect("valid Rust tokens"),
        2
    );
}

#[test]
fn ignores_attribute_text_in_comments_and_literals() {
    let source = r####"
        // #![allow(dead_code)]
        const TEXT: &str = r###"#[allow(dead_code)]"###;
        #[cfg_attr(feature = "allow", derive(Clone))]
        #[expect(dead_code, reason = "the probe is intentionally unused")]
        struct Probe;
        "####;
    assert_eq!(
        allow_policy_violation_count(source).expect("valid Rust tokens"),
        0
    );
}

#[test]
fn follows_literal_includes_cycle_safely() {
    let root = policy_fixture_root("literal-include").expect("fixture root should be creatable");
    fs::write(root.join("lib.rs"), "include!(\"payload.inc\");")
        .expect("fixture root source should be writable");
    fs::write(
        root.join("payload.inc"),
        "#[allow(dead_code)] fn included() {}\ninclude!(\"lib.rs\");",
    )
    .expect("included fixture source should be writable");

    let violations = project_policy_violations(&root).expect("fixture project should be readable");
    assert_eq!(violations.len(), 1);
    assert!(violations[0].contains("payload.inc"));
}

#[cfg(unix)]
#[test]
fn reports_symlinks_instead_of_following_them() {
    let root = policy_fixture_root("symlinks").expect("fixture root should be creatable");
    let outside =
        policy_fixture_root("symlinks-outside").expect("fixture root should be creatable");
    fs::write(
        outside.join("hidden.rs"),
        "#[allow(dead_code)] fn hidden() {}",
    )
    .expect("the outside source should be writable");
    std::os::unix::fs::symlink(&outside, root.join("linked")).expect("link the folder");

    let violations = project_policy_violations(&root).expect("fixture project should be readable");
    assert_eq!(violations.len(), 1, "{violations:?}");
    assert!(violations[0].contains("is a symlink"), "{violations:?}");
}

#[test]
fn rejects_opaque_includes_and_custom_module_paths() {
    let root = policy_fixture_root("opaque-inputs").expect("fixture root should be creatable");
    fs::write(
        root.join("lib.rs"),
        "include!(concat!(env!(\"OUT_DIR\"), \"/generated.rs\"));\n#[path = \"payload.inc\"] mod payload;\n#[cfg_attr(test, path = \"conditional.inc\")] mod conditional;",
    )
    .expect("fixture root source should be writable");

    let violations = project_policy_violations(&root).expect("fixture project should be readable");
    assert_eq!(violations.len(), 3);
    assert!(
        violations
            .iter()
            .any(|violation| violation.contains("non-literal include!"))
    );
    assert_eq!(
        violations
            .iter()
            .filter(|violation| violation.contains("uses #[path]"))
            .count(),
        2
    );
}

#[test]
fn prunes_generated_roots_without_hiding_nested_source_directories() {
    let root = policy_fixture_root("nested-exclusion").expect("fixture root should be creatable");
    fs::write(root.join("Cargo.toml"), "[workspace]\n").expect("the manifest should be writable");
    fs::create_dir_all(root.join("vendor")).expect("root vendor directory should be creatable");
    fs::write(
        root.join("vendor/generated.rs"),
        "#[allow(dead_code)] fn generated() {}",
    )
    .expect("generated source should be writable");

    let build = root.join("src/build-elsewhere");
    fs::create_dir_all(&build).expect("a second build directory should be creatable");
    fs::write(
        build.join("CACHEDIR.TAG"),
        "Signature: 8a477f597d28d172789f06886806bc55",
    )
    .expect("the cache tag should be writable");
    fs::write(
        build.join("out.rs"),
        "#[allow(dead_code)] fn generated() {}",
    )
    .expect("generated source should be writable");

    let nested = root.join("src/vendor");
    fs::create_dir_all(&nested).expect("nested vendor source should be creatable");
    fs::write(
        nested.join("mod.rs"),
        "#[path = \"payload.inc\"] mod payload;",
    )
    .expect("nested source should be writable");
    fs::write(nested.join("payload.inc"), "fn payload() {}")
        .expect("nested payload should be writable");

    let violations = project_policy_violations(&root).expect("fixture project should be readable");
    assert_eq!(violations.len(), 1);
    assert!(names_file(&violations[0], "src/vendor/mod.rs"));
}

/// Cargo reruns a copied tree's up-to-date test binary, whose compile-time
/// `CARGO_MANIFEST_DIR` still names the original tree, so the value Cargo
/// sets at run time wins.
fn project_root() -> PathBuf {
    env::var_os("CARGO_MANIFEST_DIR")
        .map_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")), PathBuf::from)
}

/// A fixture project's folder, which this process alone writes and which is
/// removed with the value. cargo-mutants runs two copies of a test binary
/// at once, so a folder shared between processes would let one test delete
/// another's files.
struct Fixture(PathBuf);

impl std::ops::Deref for Fixture {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for Fixture {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "removing a fixture is best-effort cleanup; a failure leaves only a folder under target/"
        )]
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// An empty folder for the fixture project `name`.
fn policy_fixture_root(name: &str) -> io::Result<Fixture> {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("allow-policy")
        .join(format!("{name}-{}", std::process::id()));
    match fs::remove_dir_all(&root) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {},
    }
    fs::create_dir_all(&root)?;
    Ok(Fixture(root))
}

/// Whether `violation` names the project file at `path`, a `/`-separated
/// path from the project root, on any platform.
fn names_file(violation: &str, path: &str) -> bool {
    violation.contains(
        &Path::new(path)
            .components()
            .collect::<PathBuf>()
            .display()
            .to_string(),
    )
}

/// Writes a one-package fixture project with the given files and returns its
/// policy violations.
fn fixture_violations(name: &str, files: &[(&str, &str)]) -> io::Result<Vec<String>> {
    let root = policy_fixture_root(name)?;
    fs::write(
        root.join("Cargo.toml"),
        format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n[workspace.lints]\n[lints]\nworkspace = true\n"
        ),
    )?;
    for (path, source) in files {
        let path = root.join(path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, source)?;
    }
    project_policy_violations(&root)
}

#[test]
fn keeps_unsafe_code_in_the_windows_adapters() {
    let root = policy_fixture_root("unsafe-scope").expect("fixture root should be creatable");
    for (path, contents) in [
        ("src/lib.rs", "#![forbid(unsafe_code)]\nmod inner;\n"),
        (
            "src/inner.rs",
            "const NOTE: &str = \"unsafe\";\nfn read() { unsafe {} }\n",
        ),
        ("crates/platform/src/lib.rs", "mod win;\n"),
        (
            "crates/platform/src/win.rs",
            "mod clock;\nfn call() { unsafe {} }\n",
        ),
        ("crates/platform/src/win/clock.rs", "unsafe fn tick() {}\n"),
        (
            "crates/platform/src/screen.rs",
            "#[unsafe(no_mangle)] fn exported() {}\n",
        ),
    ] {
        let path = root.join(path);
        fs::create_dir_all(path.parent().expect("fixture files sit in a folder"))
            .expect("fixture folders should be creatable");
        fs::write(path, contents).expect("fixture files should be writable");
    }

    let violations = unsafe_policy_violations(&root).expect("fixture project should be readable");
    assert_eq!(violations.len(), 2, "{violations:?}");
    for path in ["src/inner.rs", "crates/platform/src/screen.rs"] {
        assert!(
            violations
                .iter()
                .any(|violation| names_file(violation, path)),
            "{path}: {violations:?}"
        );
    }
}

#[test]
fn project_sources_keep_unsafe_code_in_the_windows_adapters() {
    let violations =
        unsafe_policy_violations(&project_root()).expect("project files should be readable");
    assert!(
        violations.is_empty(),
        "unsafe code breaks its policy; each violation names its fix: {}",
        violations.join(", ")
    );
}

#[test]
fn project_sources_contain_no_policy_violations() {
    let root = project_root();
    let violations = project_policy_violations(&root).expect("project files should be readable");

    assert!(
        violations.is_empty(),
        "first-party sources break the source policy; each violation names its fix: {}",
        violations.join(", ")
    );
}
