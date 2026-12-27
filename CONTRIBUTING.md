# Contributing

Thanks for helping. Bug reports with a small net that shows the problem are the most useful
contribution of all.

By taking part you agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Reporting

- **Bugs and wrong simulation results:** open a [bug report](../../issues/new?template=bug_report.yml)
  and attach the net file.
- **A new element of the formalism** (arc, transition or place kind): open a
  [formalism extension](../../issues/new?template=formalism_extension.yml) proposal first, with its
  exact semantics and an example net, so the rules are agreed before any code.
- **Security problems:** see [SECURITY.md](SECURITY.md), never a public issue.

## Development setup

1. Install Rust with [rustup](https://rustup.rs). The toolchain and components are picked up from
   `rust-toolchain.toml`. On Windows you also need the
   [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with
   *Desktop development with C++*.
2. On Linux install the libraries the GUI links against:

   ```sh
   sudo apt-get install libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev libssl-dev
   ```

3. Build and run:

   ```sh
   cargo run -p petri-illustrator
   ```

   Or, with [just](https://just.systems) and [watchexec](https://watchexec.github.io)
   (`cargo install --locked just watchexec-cli`), `just dev` restarts the editor on every
   change; `just` lists the other commands (`check` runs what CI runs).

## Before opening a pull request

Run what CI runs:

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

- Keep `petri-core`, `petri-sim` and `petri-io` free of GUI code; see
  [docs/architecture.md](docs/architecture.md).
- Keep files under about 500 lines: a module that outgrows it (`canvas.rs`) becomes a folder of
  smaller ones by meaning (`canvas/keys.rs`, `canvas/nodes.rs`), long tests in a file of their own
  (`canvas/link_tests.rs`).
- A new text of the interface goes through `tr` or `trf!` and into every file of
  `crates/petri-illustrator/assets/languages`; a test names the ones missing.
- Every change to firing rules or the simulation comes with tests: exact ones for deterministic
  nets, statistical ones (mean over many seeded runs, with a tolerance) for stochastic nets.
- Raise the version (`version` in the root `Cargo.toml`, shown in *Help → About*) in every pull
  request that changes the program: the second number for a new feature, the third for fixes only.
- A change to the file format must still open files written by the previous version, or bump the
  format version and convert old files on load.
  Files of earlier versions are in `crates/petri-io/tests/files`; add one when the format gains
  something, never change those there.
- One topic per pull request; describe what changed and how you checked it.

## Branches and commits

- Branch from `main`: `feature/…`, `fix/…`, `docs/…`, `chore/…`.
- Write commit messages in the imperative, with a short first line: `Add reset arc kind`.
- Pull requests are merged after CI passes and a review.

## Releasing

1. Raise the version in a pull request and merge it; wait for CI on `main` (Windows and macOS are
   checked only there).
2. Tag that commit and push the tag: `git tag v1.2.3 && git push origin v1.2.3`. The *Release*
   workflow builds the program for each system into a draft release.
3. Try the builds, edit the notes, publish the draft.

The names of the files have no version and stay the same: the README links to those of the latest
release.

Run by hand (*Actions → Release → Run workflow*), the workflow only builds. After changing
`crates/petri-illustrator/assets/app/icon.svg`, `cargo test -- --ignored icon` renews the files made
from it.

## Adding an arc kind

1. Implement `petri_core::ArcKind` for a new type: `id`, `enables`, and where needed `consumes` and
   `priority_bonus`.
2. Register it in `ArcKindRegistry::with_builtins` (or in your own registry).
3. Add unit tests for the kind and a test net that uses it.
4. Describe its semantics and notation in the docs.
