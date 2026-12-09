#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
RUST_DIR="$ROOT_DIR/rust"
HEADERS_DIR="$RUST_DIR/include"
OUT_XCFRAMEWORK="$ROOT_DIR/Artifacts/CSvgRenderCore.xcframework"
MODE="${1:-macos-host}"

# Prefer keg-only Homebrew rustup if present (required for cross-compiling Apple targets).
if [[ -x "/opt/homebrew/opt/rustup/bin/cargo" ]]; then
    export PATH="/opt/homebrew/opt/rustup/bin:$PATH"
fi

export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-15.0}"
export IPHONEOS_DEPLOYMENT_TARGET="${IPHONEOS_DEPLOYMENT_TARGET:-18.0}"

echo "Building CSvgRenderCore ($MODE) using $(rustc --version)..."

rm -rf "$OUT_XCFRAMEWORK"
mkdir -p "$ROOT_DIR/Artifacts"

build_target() {
    local target="$1"
    echo "-> cargo build --release --target $target"
    (cd "$RUST_DIR" && cargo build --release --target "$target")
}

case "$MODE" in
    macos-host)
        HOST_ARCH="$(uname -m)"
        if [[ "$HOST_ARCH" == "arm64" ]]; then
            TARGET="aarch64-apple-darwin"
        else
            TARGET="${HOST_ARCH}-apple-darwin"
        fi
        build_target "$TARGET"
        LIB_PATH="$RUST_DIR/target/$TARGET/release/libsvg_render_core.a"
        ls -lh "$LIB_PATH"
        xcodebuild -create-xcframework \
            -library "$LIB_PATH" -headers "$HEADERS_DIR" \
            -output "$OUT_XCFRAMEWORK"
        ;;
    apple-all)
        # macOS universal (arm64 + x86_64)
        build_target aarch64-apple-darwin
        build_target x86_64-apple-darwin
        # iOS device (arm64)
        build_target aarch64-apple-ios
        # iOS Simulator universal (arm64 + x86_64)
        build_target aarch64-apple-ios-sim
        build_target x86_64-apple-ios

        LIPO_DIR="$RUST_DIR/target/universal"
        rm -rf "$LIPO_DIR"
        mkdir -p "$LIPO_DIR/macos" "$LIPO_DIR/ios-sim"

        lipo -create \
            "$RUST_DIR/target/aarch64-apple-darwin/release/libsvg_render_core.a" \
            "$RUST_DIR/target/x86_64-apple-darwin/release/libsvg_render_core.a" \
            -output "$LIPO_DIR/macos/libsvg_render_core.a"

        lipo -create \
            "$RUST_DIR/target/aarch64-apple-ios-sim/release/libsvg_render_core.a" \
            "$RUST_DIR/target/x86_64-apple-ios/release/libsvg_render_core.a" \
            -output "$LIPO_DIR/ios-sim/libsvg_render_core.a"

        echo "Static library sizes:"
        ls -lh \
            "$RUST_DIR/target/aarch64-apple-darwin/release/libsvg_render_core.a" \
            "$RUST_DIR/target/x86_64-apple-darwin/release/libsvg_render_core.a" \
            "$RUST_DIR/target/aarch64-apple-ios/release/libsvg_render_core.a" \
            "$RUST_DIR/target/aarch64-apple-ios-sim/release/libsvg_render_core.a"

        xcodebuild -create-xcframework \
            -library "$LIPO_DIR/macos/libsvg_render_core.a" -headers "$HEADERS_DIR" \
            -library "$RUST_DIR/target/aarch64-apple-ios/release/libsvg_render_core.a" -headers "$HEADERS_DIR" \
            -library "$LIPO_DIR/ios-sim/libsvg_render_core.a" -headers "$HEADERS_DIR" \
            -output "$OUT_XCFRAMEWORK"
        ;;
    *)
        echo "Usage: $0 [macos-host|apple-all]" >&2
        exit 1
        ;;
esac

echo "Created $OUT_XCFRAMEWORK"
du -sh "$OUT_XCFRAMEWORK"
