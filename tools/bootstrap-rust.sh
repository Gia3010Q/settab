#!/bin/sh
# Install Rust without modifying shell profiles. Default is ~/.cargo as requested.
set -eu
: "${CARGO_HOME:=$HOME/.cargo}"
: "${RUSTUP_HOME:=$HOME/.rustup}"
export CARGO_HOME RUSTUP_HOME
installer=$(mktemp /tmp/settab-rustup.XXXXXX)
trap 'rm -f "$installer"' EXIT HUP INT TERM
curl --proto '=https' --tlsv1.2 --fail --location --connect-timeout 15 --max-time 60 https://sh.rustup.rs -o "$installer"
sh "$installer" -y --profile minimal --default-toolchain stable --no-modify-path
"$CARGO_HOME/bin/rustup" component add rustfmt clippy
