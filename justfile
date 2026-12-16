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
