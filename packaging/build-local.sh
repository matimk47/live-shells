#!/usr/bin/env bash
# Builds the Linux and Windows releases into dist/ on a Linux machine, without CI.
#
#   packaging/build-local.sh
#
# Needs Docker, cargo-xwin, Wine and 7z. macOS cannot be built here (it needs Apple's SDK):
# run the Release workflow for it.
set -euo pipefail
cd "$(dirname "$0")/.."

target=$(cargo metadata --format-version 1 --no-deps | grep -o '"target_directory":"[^"]*"' | cut -d'"' -f4)

# The Dockerfile copies nothing in, so it is given no build context. It uses the host's network
# because name lookups fail on Docker's own on some machines.
docker build --network host -q -t live-shells-linux-build - <packaging/linux.Dockerfile

mkdir -p "$target/linux-release"
docker run --rm --user "$(id -u):$(id -g)" \
    -v "$PWD:/src" -w /src \
    -v "$(rustc --print sysroot):/rust:ro" \
    -v "${CARGO_HOME:-$HOME/.cargo}/registry:/cargo/registry" \
    -v "$target/linux-release:/target" \
    -e CARGO_HOME=/cargo -e CARGO_TARGET_DIR=/target -e TARGET_DIR=/target \
    -e PATH=/rust/bin:/usr/bin:/bin \
    live-shells-linux-build packaging/package.sh linux-x86_64

# One after the other: each smoke test hides assets/ while it runs.
TARGET_DIR=$target packaging/package.sh windows-x86_64
