# Rust standards

This page explains how the Rust checks work and where they stop. `Cargo.toml`,
`clippy.toml`, `deny.toml`, and `.config/mise/conf.d/rust.toml` hold the
enforcement.

## Toolchain

`rust-toolchain.toml` is the one compiler pin. mise reads it, so `mise install`,
rustup, and editors select the same compiler and components. `rust-version` in
`Cargo.toml` is the minimum supported Rust version that Clippy reads; raise it
deliberately.

mise installs cargo-deny from aqua, and cargo-machete, cargo-nextest, and
cargo-mutants from their GitHub release binaries. cargo-mutants publishes
x86_64 binaries only, so mise skips it on macOS.

Cargo tasks share one build-directory lock, so the gate runs Clippy, the
documentation build, and the tests in a fixed order.
`rust:policy` runs beside them. The mutation lane waits for all of them, then
cargo-mutants builds in its own copy of the tree.

## Lint wall

The workspace pins Rust, uses edition 2024, denies `unsafe` code outside the
Windows adapters (see [architecture](Architecture.md#unsafe-code)), requires
documented public API with `Debug` implementations, denies rustdoc warnings,
checks doctests, and runs Clippy on every target and feature with warnings
promoted to errors. The wall lives in `[workspace.lints]`, and every package
inherits it with `[lints] workspace = true`. Comments in `Cargo.toml` name the
invariant each group defends and the reason for each relaxed lint.

Panic-class lints, the print macros, and the shared-state types that
`clippy.toml` disallows are denied. Test code gets only the exemptions that the
`allow-*-in-tests` settings in `clippy.toml` grant. Release builds keep integer
overflow checks.

An exception is a per-site `#[expect(lint, reason = "...")]`, which fails once
the lint stops firing. `#[allow]` is rejected everywhere: `Cargo.toml` forbids
`allow_attributes` and `allow_attributes_without_reason`, so the compiler also
rejects an attempt to expect or allow either one away.

## Ownership boundary

`clippy.toml` bans `Mutex`, `RwLock`, `Rc`, atomics, and similar types. That
encodes one architecture: a single owner for application state, pure
`(state, event)` transitions, and messages to the owner. A library or driver
that needs shared state, or a framework that expects it, such as Tauri's
managed state, changes `disallowed-types` and the state cases in
`policy-fixtures/lint-wall.rs.in` together, with the owner's
approval. A single site inside an application uses a reasoned `#[expect]`.

## Source policy scan

`tests/allow_policy.rs` checks that every package, the root included,
inherits the lint wall and keeps Cargo's conventional target layout, so the
scan knows every crate root. It walks the tree, follows no symlink and reports
any it finds, and skips `.git`, `node_modules`, any folder that holds a
`CACHEDIR.TAG` as every Cargo build folder does, and `target`, `vendor`,
`mutants.out`, and `mutants.out.old` beside a manifest. It parses every other
Rust source, and rejects:

- `#[allow]` in any form, including `cfg_attr`-nested, raw `r#allow`, and
  attributes inside macro bodies;
- `#[expect]` that names more than one lint or a lint group, as the pinned
  toolchain's `-W help` lists them;
- crate-level `#![expect]` outside test roots;
- outside test code, panic-lint expectations that cover a module, `impl`, or
  `trait`, and calls to `assert!`, `assert_eq!`, and `assert_ne!`;
- `unsafe` outside the `win.rs` modules of `actions`, `platform`, and
  `sources`, and a library or binary root of any other package without
  `#![forbid(unsafe_code)]`.

Test code is a Cargo test target, an item under a `cfg` that requires `test`,
or a function with a `test` attribute. The scan follows the module tree from
each target root through `mod` declarations and literal `include!` inputs.

The scan cannot see macro output. A macro that builds an `allow` from split or
generated tokens is a prohibited bypass that review must catch. Non-literal
`include!` and custom `#[path]` modules fail, because the scan cannot prove
their inputs. Every input must stay inside the project root.

## Lint-wall proof

`rust:policy` proves that the wall fires. `tests/lint_wall.rs` runs Clippy
with warnings denied over `policy-fixtures/lint-wall.rs.in` in a scratch
package that takes the workspace's lints, edition, and `rust-version`, and the
project's `clippy.toml`. Each `//~ ERROR <code>` comment marks a diagnostic
that line must report; a missing or unexpected diagnostic fails the task. The
probe defends what nothing else checks: that the `clippy.toml` entries
resolve, which a typo would make silent, and that the wall covers
`#[cfg(test)]` code. Change the probe and the test's list of codes together
with the wall.

## Dependencies

`rust:lock` refreshes `Cargo.lock` without upgrading unrelated packages. Every
other Cargo task runs with `--locked`, so a stale lock fails. `rust:deny` fails
on advisories, unmaintained or yanked crates, disallowed licenses, wildcard
requirements, and unknown registries, and warns on duplicate versions.
`rust:machete` fails on unused `[dependencies]` entries; it does not check dev
or build dependencies.

`tests/dependency_policy.rs` checks the version requirements in every Cargo
manifest and `package.json`. A requirement is a plain `major.minor.patch` floor
that takes compatible releases, never `=`, a wildcard, or a range; write the
version in use when you add or upgrade a dependency, and the lockfiles pin
what builds. A crate that more than one package uses comes from
`[workspace.dependencies]`. Only what must match a counterpart holds to its
minor with `~`, and the test checks that the pair shares it: `tauri` and its
hotkey plugin with their `@tauri-apps/*` packages, and TypeScript with
`oxlint-tsgolint`.
`react` and `react-dom` name the same version, and release profiles live in
the root manifest, with overflow checks on.

## Mutation testing

`rust:mutants` mutates the whole workspace. `rust:mutants:diff` mutates code
changed since the merge base with `MUTANTS_BASE_REF`, which defaults to
`origin/main`, then local `main`. The checkout must contain the merge base.
Untracked files fail the lane; stage them with `git add -N`. A diff that selects no mutants
passes.

`rust:standards:check` runs the diff lane, so the gate finishes in minutes
rather than hours. In the quality workflow the `quality` job runs the rest of
the gate, and the `mutants` jobs split the lane: with `MUTANTS_SHARD` set to
`k/n`, either lane tests only the kth of n shards of the selected mutants, so
together the jobs test every one. A stack of pull requests that lands on main
as one squash pushes a diff as large as the whole stack, and the shards keep
that run within each job's time limit. Each shard lists its selected mutants
before installing the webview libraries, restoring the build and model caches,
or building the setup UI. An empty shard finishes after listing. On a pull
request, CI compares the tested merge commit with its first parent. On a
push to main, CI compares with the previous tip, which covers the whole
merged pull request or stack.

The shard count is set for the shortest wall time. The repository is
public, so GitHub's standard runners cost nothing, but its free plan runs at
most 20 of the account's jobs at once. The quality workflow's `quality`,
`windows`, and `footprint` jobs start beside the shards, so 17 shards all
start at once. Each shard spends about three minutes on setup, the build,
and the baseline, and a shard past the 17th would also wait for one of those
jobs to finish, so it would add more time than its share of the mutants
saves. `.cargo/mutants.toml` deals the mutants out round-robin, so each shard
gets a share of every file: a mutant in a crate deep in the workspace, such as
the number reader's, rebuilds and retests every package above it, and a
slice of them would run far longer than the other shards. A rewrite of the
number reader selects about 530 mutants, and its 17 shards each take 17 to
26 minutes. The mutation step stops before the job's `timeout-minutes`, so a
shard that runs too long keeps its log and uploads its `mutants.out/`.

The **Mutation sweep** workflow, `.github/workflows/mutation-sweep.yml`, runs
`rust:mutants` over the whole workspace in shards. Only a manual run starts it,
and it is not a merge gate: run it on `main` as a final check before a
[release](Installer.md#builds). It catches a mutant that survives only once two
merged changes meet, which the diff lane misses until a later change edits its
line. Its shards take the mutants round-robin too, and each shard keeps its
`mutants.out/` as a run artifact for the workflow's `retention-days`. A shard
fails when a mutant survives or times out, or when the unmutated baseline
fails; its `mutants.out/` says which.

The sweep has no other jobs, so it runs 20 shards, all the free plan runs at
once; other workflows' jobs wait for a runner while it runs. A runner tests
about 100 mutants an hour in the diff lane, so each shard's share of the
workspace's 4,400 mutants takes a little over two hours, inside the job's
`timeout-minutes`. Check the shards' times after a sweep. As the workspace
grows past what 20 shards test inside the limit, raise the limit, since a
shard past the 20th waits for a runner.
`cargo mutants --list --workspace --all-features | wc -l` counts the mutants
without building anything.

The diff lane mutates only changed source lines, so a pull request that only
removes or weakens tests, or changes only mutation configuration, selects no
mutants. Run `rust:mutants` on its branch to check the whole workspace before
merging it; the owner may run the mutation sweep on that branch instead.

Both lanes run two mutants at once (`--jobs=2`), since each mutant's build waits
on its linker most of the time. CI sets `MUTANTS_COPY_TARGET=true` for both
lanes, so cargo-mutants copies `target/` into its build directories and the
baseline reuses the builds already there. A local run leaves it off, so it
doesn't copy a developer's whole `target/` twice. The copy gives every file a
new modification time, so Cargo would take a stale workspace build in it, such
as one from a build cache saved at an older commit, for a current one. With the
copy on, each lane therefore first runs, in place, the build that
cargo-mutants runs for each mutant, which is quick when `target/` is already
current. The standards gate starts the diff lane only after the other Cargo
tasks finish, so the copy never catches a build half written. Both lanes also
run every workspace package's tests against each mutant
(`--test-workspace=true`), because a mutant in one crate can be caught by
another crate's tests. The baseline times only the mutated packages' tests, so
a test timeout derived from it is too short for a mutant's whole-workspace
run; `.cargo/mutants.toml` sets a floor under it. Whether testing only the
mutated package catches the same mutants is still to be measured.

cargo-mutants leaves ignored files out of its copy of the tree, and the setup
app's [text reader model](Setup-app.md#the-text-reader) is one. Both lanes
run `ocr:model` and set `APPYTAPPY_TEXT_READER_MODEL` to the downloaded
file, so the test that reads with the model finds it from the copy. The diff
lane downloads the model only after selecting work.

cargo-mutants owns `mutants.out/`: it moves the previous report to
`mutants.out.old/` before it writes a new one. Its lock on the directory lasts
only while it runs, not through the check that follows, so a second lane in
the same tree can replace the report that the first is about to check. Run
one mutation lane at a time in a tree; CI runs one on each runner. cargo-mutants fails the run for
a surviving mutant, a timeout, or a failed baseline. `scripts/check-mutants.sh`
then checks the two rules that are the project's own, and
`tests/mutation_check.rs` tests it. A full report must test at least one
mutant that builds. A diff report may hold only unviable mutants, as a
shard of a small change can, but only when each mutant's log shows a compiler
error in the mutated file: a broken build directory, or a build killed for
memory or disk, also leaves every mutant unviable. A surviving mutant is a
review finding.

A mutant that makes a loop run forever fails its tests by the test timeout,
but one that also grows memory can outlast it: on a runner with swap, the
machine slows until the shard's time limit stops it, and the mutant is never
counted. Both workflows' shards turn swap off, so the kernel's out-of-memory
killer ends such a test and the mutant counts as caught. A fill that pushes a
pixel only when its slot is not yet set is one, since deleting the `!` in
`!*slot` pushes the same pixels forever. Write such a guard as a pattern,
such as `let Some(slot @ &mut false) = held.get_mut(next)`, because
cargo-mutants does not mutate patterns. Keep `max_shrink_iters` low on slow
properties too, since a mutant that fails one can time out while it shrinks.

`scripts/select-mutants.sh` writes the diff to its path argument and lists
its selected mutants without building or downloading the text model. Both
the diff lane and the quality workflow use it. A selection failure fails the
check; an empty selection succeeds without building anything.

## Repository settings

`CODEOWNERS` assigns every path to the owner, because source files can carry
mutation classifications and lint expectations. The settings that make that a
gate live on GitHub: require the `quality` and `windows` checks and Code
Owner review, dismiss stale approvals on new commits, and disallow bypassing
protection. No rule requires the `mutants` checks, so their names can change
with the shard count.
