# Agent Guide

AppyTappy is a Windows background app that runs automations when another
application reaches a state, such as a certain number appearing in a region of
its window or an icon becoming visible. `CONTEXT.md` defines its terms. The
developer pages in `wiki/` own the architecture and its contracts: read the page
that owns a change before you change it.

The gate, the lints, and the policy tests under `tests/` enforce the mechanical
rules, and their messages say what to fix. This file holds what they cannot
check.

## Commands

`mise run standards` applies autofixes, and `mise run standards:check` is the
gate: run it before handoff and report each part you skip, with the reason.
`mise tasks` lists the rest; extend a task before you add one.

AppyTappy ships for Windows only. The Linux gate compiles the `win.rs` adapters
out, so CI proves them on Windows with `rust:lint`, `rust:doc`, `rust:test`, and
`rust:footprint`. Tasks are POSIX `sh`, and on Windows mise runs from Git Bash.

## Leave it current

The repository holds current contracts; git holds history. Nothing is released,
so there is no compatibility promise: no shims, aliases, deprecations, dual code
paths, format migrations, or version-numbered names. A change that makes
something obsolete deletes it, with its tests, fixtures, and docs.

- Shipped code has no test-only branches or diagnostic surfaces. `#[cfg(test)]`
  instrumentation is fine when it leaves production behavior unchanged, and so
  is a seam production also uses, such as a seed.
- Back each lasting claim with a check in the gate, not with prose. A one-off
  diagnostic leaves with its question, and its result goes in the commit
  message. Notes go in `.scratch/` and run output in `artifacts/`.
- Prefer a native toolchain guarantee to a custom check, and measure the
  gate's cost before you add one.

## Principles

- Complexity is the enemy ([grugbrain.dev](https://grugbrain.dev/)). Prefer
  boring code with local state, explicit side effects, and direct data flow.
  Small duplication beats premature indirection.
- Build deep modules with small interfaces. Fold shallow wrappers into their
  callers, and split a module that holds two responsibilities.
- Understand why code exists before you delete it; once it serves no current
  contract, delete it.
- Name things in `CONTEXT.md` vocabulary.
- Comments explain an invariant, a non-obvious algorithm, a trust boundary, or
  a public interface, never an old implementation.
- Optimize only what a measurement shows matters.
- Repair the cause of a failure. A retry does not turn a divergence into a
  pass.

## Ownership and state

State has one owner. Program-owned counters, IDs, and dispatch state live on the
root model; cross-thread work moves over channels to the thread that owns the
state; transitions are pure `(state, event)` functions where they can be.
`clippy.toml` disallows locks, cells, atomics, and `Rc`. Before you use one,
name the value and say why it cannot live on its owner or arrive as an event.
Immutable `Arc` snapshots and compute-once constants are fine. Prefer a borrow or
a move to a clone made only to satisfy the borrow checker.

In async code, move blocking work off executor threads.

## Invariants and errors

- Carry invariants in types: newtypes at trust boundaries, enums for variants
  and for parameters that pick a mode, and a non-optional type for a value
  that is always there. When fields can hold a combination that names no
  state, use one type that names the states.
- Handle external failures with typed errors that keep their `source()` and
  name the operation and a non-sensitive path or value. Propagate output write
  errors, and return failures from `main`.
- Discard a `#[must_use]` value only with `let _ =` under a reasoned
  `clippy::let_underscore_must_use` expectation. The lints cannot see `_ =`,
  `drop(...)`, an unused `_name` binding, or an empty error arm.
- Keep paths as `Path` and `PathBuf` until a presentation boundary. Keep custom
  equality, ordering, and hashing consistent, and test their laws.
- Teardown that flushes, sends, or waits goes in a consuming method that
  returns `Result`, such as `close` or `join`, called on every success path.
  `Drop` only releases what the value owns: it never waits on a thread,
  channel, lock, process, or the network.
- Pick `checked_`, `saturating_`, or `wrapping_` arithmetic by what the domain
  means. Hash iteration order never reaches output.
- Reserve `debug_assert!` for contracts whose removal cannot make a release
  build wrong. A panic never crosses an FFI boundary.
- Redact secrets in `Debug` and `Display`, and test the redaction.

## Exceptions and workspace policy

The lint wall in `Cargo.toml` and `tests/allow_policy.rs` reject `#[allow]`,
broad expectations, and asserts outside tests. When an exception is right, put
one lint in `#[expect(lint, reason = "...")]` on the smallest statement or
item, and name the invariant that holds and why restructuring is worse. Never
shape production behavior around a checker. Clippy does not lint doctests, so
doc examples use `?`, not `unwrap()`.

`unsafe` code stays in the `win.rs` adapters, each block with a reasoned
expectation and a `SAFETY` comment. Widening that scope needs the owner's
approval, and so does relaxing any enforcement: explain the change and wait.

For each added dependency, state the complexity it removes.

## Tests and mutation

A behavior change needs a test that fails without it. A test defends behavior,
an invariant, a failure mode, or a trust boundary that types and the gate do
not already enforce.

- Do not test getters, constructors, framework behavior, or that a retired
  feature is gone, and do not write tests that can only pass.
- Show that a new assertion can fail: reproduce a bug with a failing test
  before the fix, or inject a fault.
- Prefer one test at the narrowest stable interface, with setup smaller than
  the behavior it protects. Prefer literal expected values.
- Use `proptest` for invariants and round trips at trust boundaries, and test
  the contract rather than reimplement the function.

A surviving mutant needs a test that kills it, removal of unreachable code, or
a per-site `#[mutants::skip]` with a reason why no test can tell it apart.
Coarser exclusions need the owner's approval.
[Mutation testing](wiki/Rust-standards.md#mutation-testing) covers the lanes.

## State machines

[State machines](wiki/State-machines.md) maps each state machine in the runtime
and the setup app, including implicit ones: state spread over fields, flags,
`Option`s, maps, or a thread's place in its loop. A change to a machine's
states, transitions, or stale-message guards updates its section in the same
change. Test it at the narrowest interface that drives it: the pure transition
where one exists, otherwise the owner's event handler. A new stale-message guard
needs a test that it drops a message with an old ID. A reachable state that
never leaves, or does the wrong thing, gets an issue under the section's **Open
problems**.

## Documentation

Docs explain current behavior and design constraints, in the present tense,
without dates or history. Update the owning page when a contract changes, state
each policy once, and point at executable config rather than restate it. Record
owner decisions on one developer page. Follow the
[Google developer documentation style guide](https://developers.google.com/style).

`wiki/` publishes to the GitHub wiki ([Wiki](wiki/Development.md#wiki)). The user
guide says how to use AppyTappy in the setup app's own words, with no
implementation; developer pages link to it rather than repeat it. A change to
what the user sees updates the user guide.

The setup app and the tray use sentence case, as Windows does, and a control
keeps its label while its work is pending. The setup app is **AppyTappy
Setup**. `apps/setup/tests/interfaceText.test.ts` checks literal labels; text
built at run time follows the same rules.

## Git and handoff

Commit messages follow Conventional Commits, with a lowercase imperative subject
of at most 72 characters. Add a body only to explain why. Keep generated and
local files out of commits. One writer owns one worktree.

For a non-trivial change, get an independent read-only review of the diff and
verify its findings before you act on them. Report to whoever asked, not in the
PR: the checked revision, what was proved, the commands run and their results,
skipped checks and why, open findings, and any growth in the tree's size, as
`mise run hygiene` prints it, that the change does not explain. Bots advise, gates block, and
humans merge.
