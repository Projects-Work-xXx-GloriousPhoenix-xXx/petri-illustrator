<div align="center">

<img src="crates/petri-illustrator/assets/app/icon.png" width="112" alt="">

# Petri Illustrator

**A desktop editor and simulator for Petri nets – with room for your own extensions of the formalism.**

[![Download for Windows](https://img.shields.io/badge/Download-Windows-2563eb?style=for-the-badge)](https://github.com/Projects-Work-xXx-GloriousPhoenix-xXx/petri-illustrator/releases/latest/download/petri-illustrator-windows-x64.zip)
[![Download for macOS](https://img.shields.io/badge/Download-macOS-2563eb?style=for-the-badge&logo=apple&logoColor=white)](https://github.com/Projects-Work-xXx-GloriousPhoenix-xXx/petri-illustrator/releases/latest/download/petri-illustrator-macos.zip)
[![Download for Linux](https://img.shields.io/badge/Download-Linux-2563eb?style=for-the-badge&logo=linux&logoColor=white)](https://github.com/Projects-Work-xXx-GloriousPhoenix-xXx/petri-illustrator/releases/latest/download/petri-illustrator-linux-x64.tar.gz)

[![Release](https://img.shields.io/github/v/release/Projects-Work-xXx-GloriousPhoenix-xXx/petri-illustrator?color=22c55e)](https://github.com/Projects-Work-xXx-GloriousPhoenix-xXx/petri-illustrator/releases/latest)
[![CI](https://github.com/Projects-Work-xXx-GloriousPhoenix-xXx/petri-illustrator/actions/workflows/ci.yml/badge.svg)](https://github.com/Projects-Work-xXx-GloriousPhoenix-xXx/petri-illustrator/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-22c55e)](#license)

[Download](#download) · [Guide](docs/guide.md) · [AI assistants](docs/mcp.md) · [Library of solutions](https://projects-work-xxx-gloriousphoenix-xxx.github.io/petri-illustrator/) · [Contributing](CONTRIBUTING.md)

![A shop with three tills as Petri objects, in a running simulation with statistics](docs/images/simulation.png)

</div>

## What it does

- **Draws nets** on a grid with an undoable editor: bent arcs, layers, colours, automatic layout,
  pictures for papers and slides.
- **Runs them**: the token game by hand, or a timed stochastic simulation with statistics, at any
  speed, to a time or until a condition comes true. Also builds the reachability tree.
- **Studies them**: a series of runs over the values of up to three parameters with its errors in a
  table and a chart, the time tokens take between two places, and the law that this time follows.
- **Petri-object models**: objects that share places, templates with parameters, one object drawn
  for 200 equal ones, object priorities. A library of your templates, with more of them online. Views of the plain net, the objects and the folded model.
- **Goes beyond plain nets**: inhibitor, information, holding and dynamic-priority arcs, coloured
  tokens, tokens with a number, channels, delays of six laws, probabilities, parameters.
- **Opens and saves PNML**, PetriObjModelPaint files included, or its own JSON.
- **Works with AI assistants**: Claude or another MCP client edits and runs the net you see.
- **Speaks eleven languages**: English, Ukrainian, German, Spanish, French, Italian, Polish, Czech,
  Russian, Japanese and Chinese.

## Download

| System | File |
|---|---|
| **Windows** 10 or newer | [petri-illustrator-windows-x64.zip](https://github.com/Projects-Work-xXx-GloriousPhoenix-xXx/petri-illustrator/releases/latest/download/petri-illustrator-windows-x64.zip) |
| **macOS** 11 or newer, Apple and Intel | [petri-illustrator-macos.zip](https://github.com/Projects-Work-xXx-GloriousPhoenix-xXx/petri-illustrator/releases/latest/download/petri-illustrator-macos.zip) |
| **Linux** x86-64, glibc 2.35 or newer (Ubuntu 22.04) | [petri-illustrator-linux-x64.tar.gz](https://github.com/Projects-Work-xXx-GloriousPhoenix-xXx/petri-illustrator/releases/latest/download/petri-illustrator-linux-x64.tar.gz) |

Unpack and start it; there is nothing to install. [Checksums](https://github.com/Projects-Work-xXx-GloriousPhoenix-xXx/petri-illustrator/releases/latest/download/SHA256SUMS.txt) ·
[all versions](https://github.com/Projects-Work-xXx-GloriousPhoenix-xXx/petri-illustrator/releases)

> [!NOTE]
> The builds are not signed with a paid certificate, so the system warns the first time. On Windows
> choose *More info → Run anyway*; on macOS, *System Settings → Privacy & Security → Open Anyway*.

When there is a newer version, the arrow at the right end of the menu bar says so: click it and choose *Update*
(on macOS it opens the page of the release). Files saved by one version open in every later one.

## First steps

1. Start the program and choose *Petri net*.
2. Press `P` and click to add places, `T` for transitions, `A` to draw arcs between them.
3. Press `V`, select a place and give it tokens in the panel on the right (or with `+`).
4. Switch to *Token game* at the top and click the green transitions, or to *Simulation* and *Run*.

Everything else, with all the keys, is in the [guide](docs/guide.md).

## Arc kinds

Arc kinds are pluggable. Built in:

- standard arcs (solid line, filled arrowhead);
- inhibitor arcs (small circle) – the transition fires only while the place holds fewer tokens
  than the weight;
- arcs of all tokens (two filled arrowheads) – take every token of the place; an output arc of that
  kind puts as many;
- information arcs (dashed line, filled arrowhead) – need the tokens but take none;
- holding arcs (dashed line, double open arrowhead) – like information arcs, and in a timed
  run a firing in progress is interrupted when the place loses its tokens;
- dynamic-priority arcs (dash-dot line, open arrowhead, the weight in a circle: ⊕, ⊖, +2, −3)
  – take no tokens and add `weight × tokens` to the transition's priority; the weight may be
  negative.

More kinds can be added the same way. See [how arc kinds work](docs/architecture.md#extensions-of-the-formalism).

## Build from source

You need [Rust](https://rustup.rs) (on Windows, also the Visual Studio Build Tools with
*Desktop development with C++*). Then:

```sh
git clone https://github.com/Projects-Work-xXx-GloriousPhoenix-xXx/petri-illustrator
cd petri-illustrator
cargo run --release -p petri-illustrator
```

On Linux, install the GUI libraries first – see [CONTRIBUTING.md](CONTRIBUTING.md#development-setup).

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
