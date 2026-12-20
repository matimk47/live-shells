#!/usr/bin/env bash
# Builds the game and packs it for one platform into dist/.
#
#   packaging/package.sh linux-x86_64|windows-x86_64|macos-universal
#
# Set TARGET_DIR if cargo's build output is not in target/. On Linux, windows-x86_64 is
# cross-built with cargo-xwin and its smoke test runs under Wine.
set -euo pipefail
cd "$(dirname "$0")/.."

platform=$1
target=${TARGET_DIR:-target}
# What runs the packed game for its smoke test.
run=()
version=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
name="live-shells-$version-$platform"
dir="dist/$name"
rm -rf "$dir"
mkdir -p "$dir"

# The game's own data and the licence of the fonts built into it.
copy_data() {
    mkdir -p "$1/assets"
    cp -r assets/content "$1/assets/"
    cp assets/fonts/OFL-Figtree.txt "$1/"
}

case $platform in
    linux-x86_64)
        cargo build --release --locked
        cp "$target/release/live-shells" "$dir/"
        copy_data "$dir"
        game="$dir/live-shells"
        ;;
    windows-x86_64)
        build=(cargo build)
        built="$target/release"
        if [[ $(uname -s) == Linux ]]; then
            build=(cargo xwin build --target x86_64-pc-windows-msvc)
            built="$target/x86_64-pc-windows-msvc/release"
            run=(wine)
        fi
        # Static C runtime, so that players need not install one.
        RUSTFLAGS="-C target-feature=+crt-static" "${build[@]}" --release --locked
        cp "$built/live-shells.exe" "$dir/"
        copy_data "$dir"
        game="$dir/live-shells.exe"
        ;;
    macos-universal)
        export MACOSX_DEPLOYMENT_TARGET=11.0
        arches=(aarch64-apple-darwin x86_64-apple-darwin)
        rustup target add "${arches[@]}"
        for arch in "${arches[@]}"; do
            cargo build --release --locked --target "$arch"
        done
        app="$dir/Live Shells.app"
        mkdir -p "$app/Contents/MacOS"
        lipo -create -output "$app/Contents/MacOS/live-shells" \
            "$target/aarch64-apple-darwin/release/live-shells" \
            "$target/x86_64-apple-darwin/release/live-shells"
        copy_data "$app/Contents/Resources"
        sed "s/@VERSION@/$version/g" packaging/Info.plist >"$app/Contents/Info.plist"
        # An ad-hoc signature: Apple silicon runs nothing unsigned.
        codesign --force --sign - "$app"
        game="$app/Contents/MacOS/live-shells"
        ;;
    *)
        echo "unknown platform: $platform" >&2
        exit 1
        ;;
esac

# The source tree is hidden so that the game has to find the content it was packed with.
mv assets assets.hidden
trap 'mv assets.hidden assets' EXIT
${run[@]+"${run[@]}"} "$game" --smoke-test
mv assets.hidden assets
trap - EXIT

cd dist
# 7z and ditto would add to an archive left by an earlier run.
rm -f "$name.zip"
case $platform in
    linux-x86_64) tar -czf "$name.tar.gz" "$name" ;;
    windows-x86_64) 7z a "$name.zip" "$name" >/dev/null ;;
    # ditto keeps the permissions and signature that a plain zip can lose.
    macos-universal) ditto -c -k --keepParent "$name" "$name.zip" ;;
esac
