#!/bin/sh
# Build the browser's STEP module (SolidCraft's kernel, crates/marcam-step) into
# web/pkg/marcam_step.wasm, and its SolidCraft design module into web/pkg/marcam_sc.wasm. Each is
# fetched only when a STEP file, or a SolidCraft design, is opened. SolidCraft comes from
# its GitHub repository at the revision pinned in crates/marcam-step/Cargo.toml.
set -e
cd "$(dirname "$0")/.."
rustup target add wasm32-unknown-unknown >/dev/null 2>&1 || true
out=target/wasm32-unknown-unknown/release-step-wasm/marcam_step.wasm
mkdir -p web/pkg
# STEP files: the kernel alone
cargo build -p marcam-step --lib --no-default-features --target wasm32-unknown-unknown --profile release-step-wasm
cp "$out" web/pkg/marcam_step.wasm
echo "web/pkg/marcam_step.wasm ($(wc -c < web/pkg/marcam_step.wasm) bytes)"
# SolidCraft designs (.sc): with SolidCraft's design reader and feature engine, fetched only when
# a design is opened (web/solidcraft.js)
cargo build -p marcam-step --lib --no-default-features --features solidcraft --target wasm32-unknown-unknown --profile release-step-wasm
cp "$out" web/pkg/marcam_sc.wasm
echo "web/pkg/marcam_sc.wasm ($(wc -c < web/pkg/marcam_sc.wasm) bytes)"
