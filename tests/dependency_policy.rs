//! Executable contract for how manifests name versions. Manifests take
//! ranges with the version in use as the floor, and the lockfiles pin what
//! builds. A crate that several packages use is written once, in the root
//! `[workspace.dependencies]`. Only what must match a counterpart holds to
//! its minor release, and its counterpart's minor matches it.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::Value as Json;
use toml::{Table, Value};

/// The crates that hold to their minor release with `~`, each with the Bun
/// packages whose minor it must match: the Tauri CLI refuses to build when a
/// crate and its package are on different minors.
const CRATE_COUNTERPARTS: [(&str, &[&str]); 2] = [
    ("tauri", &["@tauri-apps/api", "@tauri-apps/cli"]),
    (
        "tauri-plugin-global-shortcut",
        &["@tauri-apps/plugin-global-shortcut"],
    ),
];

/// Bun packages that hold to their minor release with `~`, besides the
/// Tauri packages above: `oxlint-tsgolint` carries the TypeScript compiler,
/// so the two move together.
const MINOR_PACKAGES: [&str; 2] = ["typescript", "oxlint-tsgolint"];

/// The Bun manifests, as `/`-separated paths from the project root.
const PACKAGE_JSONS: [&str; 2] = ["package.json", "apps/setup/package.json"];

/// The dependency tables of a Cargo manifest, target-specific ones included.
const DEPENDENCY_TABLES: [&str; 3] = ["dependencies", "dev-dependencies", "build-dependencies"];

/// Cargo reruns a copied tree's up-to-date test binary, whose compile-time
/// `CARGO_MANIFEST_DIR` still names the original tree, so the value Cargo
/// sets at run time wins.
fn project_root() -> PathBuf {
    env::var_os("CARGO_MANIFEST_DIR")
        .map_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")), PathBuf::from)
}

fn read_toml(path: &Path) -> io::Result<Table> {
    fs::read_to_string(path)?
        .parse()
        .map_err(|error| io::Error::other(format!("{}: {error}", path.display())))
}

fn read_json(path: &Path) -> io::Result<Json> {
    serde_json::from_str(&fs::read_to_string(path)?)
        .map_err(|error| io::Error::other(format!("{}: {error}", path.display())))
}

/// The workspace members' manifests, expanding a trailing `/*`, the one
/// pattern the root manifest uses.
fn member_manifests(root: &Path, workspace: &Table) -> io::Result<Vec<PathBuf>> {
    let mut manifests = Vec::new();
    let members = workspace
        .get("members")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str);
    for member in members {
        if let Some(parent) = member.strip_suffix("/*") {
            let mut found: Vec<PathBuf> = fs::read_dir(root.join(parent))?
                .map(|entry| entry.map(|entry| entry.path().join("Cargo.toml")))
                .collect::<io::Result<_>>()?;
            found.retain(|manifest| manifest.is_file());
            found.sort();
            manifests.extend(found);
        } else {
            manifests.push(root.join(member).join("Cargo.toml"));
        }
    }
    Ok(manifests)
}

/// Each dependency a manifest names, with its specification, from every
/// dependency table, target-specific ones included.
fn dependencies(manifest: &Table) -> Vec<(&str, &Value)> {
    let targets = manifest
        .get("target")
        .and_then(Value::as_table)
        .into_iter()
        .flat_map(|targets| targets.values().filter_map(Value::as_table));
    let mut found = Vec::new();
    for table in std::iter::once(manifest).chain(targets) {
        for kind in DEPENDENCY_TABLES {
            if let Some(entries) = table.get(kind).and_then(Value::as_table) {
                found.extend(entries.iter().map(|(name, spec)| (name.as_str(), spec)));
            }
        }
    }
    found
}

/// A dependency's version requirement, or `None` for one that inherits it
/// from the workspace or names no version.
fn requirement(spec: &Value) -> Option<&str> {
    spec.as_str()
        .or_else(|| spec.get("version").and_then(Value::as_str))
}

fn inherits(spec: &Value) -> bool {
    spec.get("workspace").and_then(Value::as_bool) == Some(true)
}

/// The `major.minor` that a `~` requirement holds to.
fn held_minor(requirement: &str) -> Option<&str> {
    let version = requirement.strip_prefix('~')?;
    let mut dots = version.match_indices('.');
    let end = dots.nth(1).map_or(version.len(), |(index, _)| index);
    version.get(..end)
}

/// What the Cargo manifests at `root` break.
fn cargo_violations(root: &Path) -> io::Result<Vec<String>> {
    let root_manifest = read_toml(&root.join("Cargo.toml"))?;
    let workspace = root_manifest
        .get("workspace")
        .and_then(Value::as_table)
        .ok_or_else(|| io::Error::other("the root manifest has no [workspace]"))?;
    let mut violations = Vec::new();
    let mut users: BTreeMap<String, Vec<(String, bool)>> = BTreeMap::new();
    let shared = workspace
        .get("dependencies")
        .and_then(Value::as_table)
        .cloned()
        .unwrap_or_default();
    let mut manifests = vec![(String::from("Cargo.toml"), root_manifest.clone())];
    for path in member_manifests(root, workspace)? {
        let name = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .display()
            .to_string();
        manifests.push((name, read_toml(&path)?));
    }
    let held: Vec<&str> = CRATE_COUNTERPARTS.iter().map(|(name, _)| *name).collect();
    let declared = shared
        .iter()
        .map(|(name, spec)| ("[workspace.dependencies]", name.as_str(), spec));
    let named = manifests.iter().flat_map(|(path, manifest)| {
        dependencies(manifest)
            .into_iter()
            .map(move |(name, spec)| (path.as_str(), name, spec))
    });
    for (path, name, spec) in declared.chain(named) {
        let Some(requirement) = requirement(spec) else {
            continue;
        };
        if requirement.trim_start().starts_with('=') {
            violations.push(format!(
                "{path}: {name} = \"{requirement}\" pins an exact version; write the version in use as the floor, and let Cargo.lock pin it"
            ));
        }
        if requirement.trim_start().starts_with('~') != held.contains(&name) {
            violations.push(format!(
                "{path}: {name} = \"{requirement}\"; only {} hold to their minor with `~`, which matches their Bun package",
                held.join(" and ")
            ));
        }
    }
    for (path, manifest) in &manifests {
        let mut seen: Vec<&str> = Vec::new();
        for (name, spec) in dependencies(manifest) {
            if !seen.contains(&name) {
                seen.push(name);
                users
                    .entry(name.to_owned())
                    .or_default()
                    .push((path.clone(), inherits(spec)));
            }
        }
        if path != "Cargo.toml" && manifest.contains_key("profile") {
            violations.push(format!(
                "{path} sets a [profile]; Cargo reads profiles only from the root manifest"
            ));
        }
    }
    for (name, uses) in &users {
        if uses.len() < 2 {
            continue;
        }
        for (path, inherited) in uses {
            if !inherited || !shared.contains_key(name) {
                violations.push(format!(
                    "{path}: {name} is used by {} packages; declare it once in the root [workspace.dependencies] and write `{name}.workspace = true`",
                    uses.len()
                ));
            }
        }
    }
    let overflow_checks = root_manifest
        .get("profile")
        .and_then(|profile| profile.get("release"))
        .and_then(|release| release.get("overflow-checks"))
        .and_then(Value::as_bool);
    if overflow_checks != Some(true) {
        violations
            .push("Cargo.toml: [profile.release] must keep overflow-checks = true".to_owned());
    }
    Ok(violations)
}

/// What the Bun manifests at `root` break, given the Cargo manifests' held
/// minors.
fn bun_violations(root: &Path) -> io::Result<Vec<String>> {
    let setup = read_toml(&root.join("apps/setup/src-tauri/Cargo.toml"))?;
    let crate_minors: BTreeMap<&str, Option<&str>> = CRATE_COUNTERPARTS
        .iter()
        .map(|(name, _)| {
            let minor = dependencies(&setup)
                .into_iter()
                .find(|(dependency, _)| dependency == name)
                .and_then(|(_, spec)| requirement(spec))
                .and_then(held_minor);
            (*name, minor)
        })
        .collect();
    let mut violations = Vec::new();
    for path in PACKAGE_JSONS {
        let manifest = read_json(&root.join(path))?;
        let mut versions: BTreeMap<&str, &str> = BTreeMap::new();
        for section in ["dependencies", "devDependencies", "overrides"] {
            let Some(entries) = manifest.get(section).and_then(Json::as_object) else {
                continue;
            };
            for (name, version) in entries {
                let Some(version) = version.as_str() else {
                    continue;
                };
                versions.insert(name, version);
                let minor =
                    name.starts_with("@tauri-apps/") || MINOR_PACKAGES.contains(&name.as_str());
                let expected = if minor { '~' } else { '^' };
                if !version.starts_with(expected) {
                    violations.push(format!(
                        "{path}: {name} is \"{version}\"; write the version in use as the floor with `{expected}`, and let bun.lock pin it"
                    ));
                }
            }
        }
        if versions.get("react") != versions.get("react-dom") {
            violations.push(format!(
                "{path}: react and react-dom take different ranges; React refuses to start when they differ, so update them together"
            ));
        }
        for (crate_name, packages) in CRATE_COUNTERPARTS {
            for package in packages {
                let Some(version) = versions.get(package) else {
                    continue;
                };
                let minor = crate_minors.get(crate_name).copied().flatten();
                if held_minor(version) != minor {
                    violations.push(format!(
                        "{path}: {package} \"{version}\" is not on the minor of the {crate_name} crate ({}); the Tauri CLI refuses to build when they differ",
                        minor.unwrap_or("not held with `~`")
                    ));
                }
            }
        }
    }
    Ok(violations)
}

#[test]
fn held_minor_reads_the_major_and_minor_of_a_tilde_requirement() {
    assert_eq!(held_minor("~2.12.5"), Some("2.12"));
    assert_eq!(held_minor("~7.0"), Some("7.0"));
    assert_eq!(held_minor("^2.12.5"), None);
}

#[test]
fn rejects_pins_stray_tildes_and_unshared_common_crates() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("dependency-policy")
        .join(std::process::id().to_string());
    for (path, contents) in [
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"crates/*\"]\n[workspace.dependencies]\nserde = \"1.0.200\"\n[profile.release]\noverflow-checks = false\n",
        ),
        (
            "crates/one/Cargo.toml",
            "[package]\nname = \"one\"\n[dependencies]\nserde.workspace = true\nlog = \"=0.4.20\"\n",
        ),
        (
            "crates/two/Cargo.toml",
            "[package]\nname = \"two\"\n[dependencies]\nserde = \"1.0.200\"\n[target.'cfg(windows)'.dev-dependencies]\nlog = \"~0.4.20\"\n[profile.dev]\nopt-level = 1\n",
        ),
    ] {
        let path = root.join(path);
        fs::create_dir_all(path.parent().expect("fixture files sit in a folder"))
            .expect("fixture folders should be creatable");
        fs::write(path, contents).expect("fixture files should be writable");
    }

    let violations = cargo_violations(&root).expect("fixture manifests should be readable");
    for expected in [
        "log = \"=0.4.20\" pins an exact version",
        "log = \"~0.4.20\"; only",
        "crates/two/Cargo.toml: serde is used by 2 packages",
        "crates/one/Cargo.toml: log is used by 2 packages",
        "crates/two/Cargo.toml sets a [profile]",
        "overflow-checks = true",
    ] {
        assert!(
            violations
                .iter()
                .any(|violation| violation.replace('\\', "/").contains(expected)),
            "{expected}: {violations:?}"
        );
    }
    assert_eq!(violations.len(), 7, "{violations:?}");
    fs::remove_dir_all(&root).expect("the fixture should be removable");
}

#[test]
fn project_manifests_name_versions_as_the_policy_says() {
    let root = project_root();
    let mut violations = cargo_violations(&root).expect("Cargo manifests should be readable");
    violations.extend(bun_violations(&root).expect("Bun manifests should be readable"));
    assert!(
        violations.is_empty(),
        "manifests break the dependency policy; each violation names its fix: {}",
        violations.join(", ")
    );
}
