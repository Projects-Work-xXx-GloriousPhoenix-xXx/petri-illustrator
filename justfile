# Developer commands: `just <name>`, or `just` to list them.
# Needs `just` (https://just.systems) and, for `dev`, `watchexec`:
#   cargo install --locked just watchexec-cli

set windows-shell := ["powershell.exe", "-NoLogo", "-NoProfile", "-Command"]

# List the commands
default:
    @just --list

# Run the editor and restart it whenever a .rs or .toml file changes
dev:
    watchexec -r -e rs,toml -- cargo run -p petri-illustrator

# Run the editor once
run:
    cargo run -p petri-illustrator

# Run the editor with optimizations
release:
    cargo run --release -p petri-illustrator

# Format, lint and test — what CI checks
check:
    cargo fmt --all
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace

# Run the tests
test:
    cargo test --workspace

# Redraw the pictures of every task in the library of solutions from its model
library:
    cargo build -p petri-illustrator
    Get-ChildItem library/tasks -Directory | ForEach-Object { ./target/debug/petri-illustrator --export (Join-Path $_.FullName model.pnml) $_.FullName }

# Serve the library of solutions at http://localhost:8000
library-serve:
    python -m http.server 8000 --directory library
