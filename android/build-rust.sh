#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ANDROID_DIR="$ROOT_DIR/android"
JNILIBS_DIR="$ANDROID_DIR/app/src/main/jniLibs"
BINDINGS_DIR="$ANDROID_DIR/app/src/main/java"

if [ -z "${ANDROID_NDK_HOME:-}" ]; then
  SDK_ROOT="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-/opt/homebrew/share/android-commandlinetools}}"
  NDK_CANDIDATE="$(ls -1d "$SDK_ROOT"/ndk/* 2>/dev/null | sort -V | tail -n 1 || true)"
  if [ -n "$NDK_CANDIDATE" ]; then
    export ANDROID_NDK_HOME="$NDK_CANDIDATE"
  else
    echo "error: ANDROID_NDK_HOME not set and no NDK found under $SDK_ROOT/ndk" >&2
    exit 1
  fi
fi

echo "Using ANDROID_NDK_HOME=$ANDROID_NDK_HOME"
cd "$ROOT_DIR"

# 16KB page-size alignment for Android 15/16+ (NDK 28+) + dead-section GC & hidden static lib symbols.
# Scoped strictly to Android targets so macOS host bindgen builds cleanly.
ANDROID_LINK_FLAGS="-C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,--gc-sections -C link-arg=-Wl,--exclude-libs,ALL"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="$ANDROID_LINK_FLAGS"
export CARGO_TARGET_X86_64_LINUX_ANDROID_RUSTFLAGS="$ANDROID_LINK_FLAGS"
export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_RUSTFLAGS="$ANDROID_LINK_FLAGS"

mkdir -p "$JNILIBS_DIR" "$BINDINGS_DIR"

TARGETS=("arm64-v8a")
if [ "${SISA_ONLY_ARM64:-0}" != "1" ] && rustup target list --installed | grep -qx "x86_64-linux-android"; then
  TARGETS+=("x86_64")
fi

NDK_ARGS=()
for t in "${TARGETS[@]}"; do
  NDK_ARGS+=(-t "$t")
done

cargo ndk "${NDK_ARGS[@]}" --platform 33 -o "$JNILIBS_DIR" build --release -p sisa_core

# Generate Kotlin UniFFI bindings from the compiled arm64 library (before stripping jniLibs).
cargo run -p sisa_core --features bindgen-cli --bin uniffi-bindgen -- \
  generate \
  --library "$ROOT_DIR/target/aarch64-linux-android/release/libsisa_core.so" \
  --language kotlin \
  --out-dir "$BINDINGS_DIR"

# Strip unneeded symbols from packaged jniLibs while leaving target/ unstripped for bindgen & symbolication.
LLVM_STRIP="$(find "$ANDROID_NDK_HOME/toolchains/llvm/prebuilt" -name llvm-strip | head -n 1 || true)"
if [ -n "$LLVM_STRIP" ]; then
  for so in "$JNILIBS_DIR"/*/libsisa_core.so; do
    if [ -f "$so" ]; then
      "$LLVM_STRIP" --strip-unneeded "$so"
    fi
  done
fi

echo "Built Rust libraries and UniFFI Kotlin bindings."
