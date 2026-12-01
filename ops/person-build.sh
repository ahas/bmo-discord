#!/usr/bin/env bash
# The program the service carries to a person's node, built for each system a node runs and laid into the
# release's person/ (docs/people.md, 「The program on the node」): Linux on x64 as a static musl binary, so any
# Linux node runs it whatever its C library, and Windows on x64 through the MinGW toolchain.
#
#   person-build.sh [folder]   build both and lay them into folder, else into the release being built
#
# Cargo runs through the testbed's Cargo verb, in the one shared build directory, which cargo metadata names.
set -euo pipefail

if [ "$#" -ge 1 ]; then
  folder="$1"
else
  folder="$(git rev-parse --show-toplevel)/../deploy-releases/$(git rev-parse HEAD | cut -c1-12)/person"
fi
mkdir -p "$folder"

target_dir="$(bmo-testbed cargo metadata --format-version 1 --no-deps | jq -r '.target_directory')"

build() {
  local target="$1" file="$2"
  bmo-testbed cargo build --release --locked --bin discord-person --target "$target"
  install -m 755 "$target_dir/$target/release/$file" "$folder/$file"
}

build x86_64-unknown-linux-musl discord-person
build x86_64-pc-windows-gnu discord-person.exe
