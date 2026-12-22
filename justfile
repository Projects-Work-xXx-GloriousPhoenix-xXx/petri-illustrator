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

# A running program cannot be replaced, but can be renamed; the renamed ones go at the next install.
# Renew target/release/petri-illustrator.exe, the copy AI assistants start (also while it runs)
install:
    cargo build --release --locked -p petri-illustrator --target-dir target/install
    New-Item -ItemType Directory -Force target/release | Out-Null
    Remove-Item target/release/petri-illustrator.old-*.exe -ErrorAction SilentlyContinue; exit 0
    if (Test-Path target/release/petri-illustrator.exe) { Move-Item target/release/petri-illustrator.exe "target/release/petri-illustrator.old-$(Get-Date -Format yyyyMMdd-HHmmss).exe" }
    Copy-Item target/install/release/petri-illustrator.exe target/release/petri-illustrator.exe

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
