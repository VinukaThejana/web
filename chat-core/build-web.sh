#!/bin/sh
# Builds the browser copy of chat-core into public/assets/js/chat-core/, which
# is committed so deploys need no wasm tools. Run it after changing this crate.
# Needs: rustup target add wasm32-unknown-unknown
#        cargo install wasm-bindgen-cli --version 0.2.132 --locked
set -eu
cd "$(dirname "$0")"
# Keep this machine's paths out of the published file.
export RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo --remap-path-prefix=$PWD=chat-core"
cargo build --release --locked --target wasm32-unknown-unknown
wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section \
	--out-dir ../public/assets/js/chat-core \
	target/wasm32-unknown-unknown/release/chat_core.wasm
