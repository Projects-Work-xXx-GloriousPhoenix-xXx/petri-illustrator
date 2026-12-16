<div align="center">

# Petri Illustrator

**A desktop editor and simulator for Petri nets — with room for your own extensions of the formalism.**

[![CI](https://github.com/Projects-Work-xXx-GloriousPhoenix-xXx/petri-illustrator/actions/workflows/ci.yml/badge.svg)](https://github.com/Projects-Work-xXx-GloriousPhoenix-xXx/petri-illustrator/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-22c55e)](#license)
[![Rust 1.95+](https://img.shields.io/badge/rust-1.95%2B-CE422B?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![egui](https://img.shields.io/badge/GUI-egui-3b82f6)](https://github.com/emilk/egui)
![Platforms](https://img.shields.io/badge/platform-Windows%20%C2%B7%20Linux%20%C2%B7%20macOS-64748b)

</div>

> **Status: early development.** The model and firing rules are in place; the canvas editor and
> the stochastic simulation engine are next. Nothing is released yet.

## What it is for

- Drawing place/transition nets on a canvas and running them, step by step or as a timed
  stochastic simulation with statistics.
- Petri-object models: nets linked into larger models, as in Petri-object modelling.
- **Extensions of the formalism.** Arc kinds are pluggable. Built in so far:
  - standard arcs;
  - inhibitor arcs — the transition fires only while the place holds fewer tokens than the weight;
  - dynamic-priority arcs — take no tokens and add `weight × tokens` to the transition's priority.

  Planned: holding arcs (interrupt a transition in progress when the place loses its token) and
  more. See [how arc kinds work](docs/architecture.md#extensions-of-the-formalism).
- Files in a native JSON format; PNML import and export are planned.

## Build from source

You need [Rust](https://rustup.rs) (on Windows, also the Visual Studio Build Tools with
*Desktop development with C++*). Then:

```sh
git clone https://github.com/Projects-Work-xXx-GloriousPhoenix-xXx/petri-illustrator
cd petri-illustrator
cargo run --release -p petri-illustrator
```

On Linux, install the GUI libraries first — see [CONTRIBUTING.md](CONTRIBUTING.md#development-setup).

## Project layout

| Crate | What it does |
|---|---|
| [`petri-core`](crates/petri-core) | Net model, markings, firing rules, arc kinds |
| [`petri-sim`](crates/petri-sim) | Simulation engine |
| [`petri-io`](crates/petri-io) | Native JSON format, PNML |
| [`petri-illustrator`](crates/petri-illustrator) | The desktop app (egui/eframe) |

More in [docs/architecture.md](docs/architecture.md).

## Contributing

Bug reports with a small net that shows the problem help most. Read
[CONTRIBUTING.md](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md). Security issues:
[SECURITY.md](SECURITY.md).

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in
this work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any
additional terms or conditions.
