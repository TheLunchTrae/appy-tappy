//! Executable contract for how manifests name versions: as ranges, which the
//! lockfiles pin, with one minor release for the packages that must share it.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

/// Dependencies that must hold to the same minor release with `~`. The Tauri
/// CLI refuses to build when a crate and its Bun package differ, and
/// `oxlint-tsgolint` carries the TypeScript compiler.
const SAME_MINOR: [(&str, &str); 4] = [
    ("tauri", "@tauri-apps/api"),
    ("tauri", "@tauri-apps/cli"),
    (
        "tauri-plugin-global-shortcut",
        "@tauri-apps/plugin-global-shortcut",
    ),
    ("typescript", "oxlint-tsgolint"),
];

#[test]
fn manifests_pin_no_exact_version_and_counterparts_share_a_minor() {
    // Cargo reruns a copied tree's up-to-date test binary, whose compile-time
    // `CARGO_MANIFEST_DIR` still names the original tree, so the value Cargo
    // sets at run time wins.
    let root = env::var_os("CARGO_MANIFEST_DIR")
        .map_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")), PathBuf::from);
    let metadata = Command::new(env!("CARGO"))
        .args(["metadata", "--no-deps", "--offline", "--format-version=1"])
        .current_dir(&root)
        .output()
        .expect("cargo runs");
    let metadata: Value = serde_json::from_slice(&metadata.stdout).expect("cargo writes JSON");
    let mut requirements = BTreeMap::new();
    for package in metadata["packages"].as_array().expect("packages") {
        for dependency in package["dependencies"].as_array().expect("dependencies") {
            let name = dependency["name"].as_str().expect("a name").to_owned();
            let requirement = dependency["req"].as_str().expect("a requirement");
            assert!(
                !requirement.starts_with('='),
                "{name} \"{requirement}\" pins an exact version; write a range, and let Cargo.lock pin it"
            );
            requirements.insert(name, requirement.to_owned());
        }
    }
    for manifest in ["package.json", "apps/setup/package.json"] {
        let source = fs::read_to_string(root.join(manifest)).expect("a readable manifest");
        let manifest: Value = serde_json::from_str(&source).expect("valid JSON");
        for section in ["dependencies", "devDependencies", "overrides"] {
            for (name, version) in manifest[section].as_object().into_iter().flatten() {
                let version = version.as_str().expect("a version");
                assert!(
                    version.starts_with(['^', '~']),
                    "{name} \"{version}\" is no range; start it with `^` or `~`, and let bun.lock pin it"
                );
                requirements.insert(name.clone(), version.to_owned());
            }
        }
    }
    let held_minor = |name: &str| {
        let version = requirements[name].strip_prefix('~');
        version
            .and_then(|version| version.rsplit_once('.'))
            .unwrap_or_else(|| panic!("{name} does not hold to its minor with `~`"))
            .0
    };
    for (one, other) in SAME_MINOR {
        assert_eq!(
            held_minor(one),
            held_minor(other),
            "{one} and {other} hold different minors; update them together"
        );
    }
}
