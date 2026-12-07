#!/usr/bin/env bash
# Prepare the Android SDK/NDK layout that xbuild and `cargo xtask android` expect.
# Designed for GitHub's ubuntu-latest runner (ANDROID_HOME preinstalled) but
# works anywhere ANDROID_HOME + a standard NDK are available.
set -euo pipefail

log() { printf '\033[36m[android-env]\033[0m %s\n' "$*"; }
die() { printf '\033[31m[android-env]\033[0m %s\n' "$*" >&2; exit 1; }

: "${ANDROID_HOME:="${ANDROID_SDK_ROOT:-}"}"
[ -n "$ANDROID_HOME" ] || die "ANDROID_HOME is not set"
export ANDROID_HOME
log "ANDROID_HOME=$ANDROID_HOME"

SDKMGR="$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager"
if [ ! -x "$SDKMGR" ]; then
  SDKMGR="$(find "$ANDROID_HOME" -path '*/bin/sdkmanager' -type f 2>/dev/null | head -1)"
fi

# Accept licenses non-interactively, then ensure the SDK pieces xbuild needs.
if [ -x "$SDKMGR" ]; then
  log "accepting SDK licenses + installing platform 33 / build-tools 35 ..."
  yes | "$SDKMGR" --licenses >/dev/null 2>&1 || true
  "$SDKMGR" "platforms;android-33" "build-tools;35.0.0" "platform-tools" >/dev/null 2>&1 || true
else
  log "sdkmanager not found; relying on preinstalled SDK packages"
fi

# Locate a standard NDK: prefer the explicit env var, else the newest under $ANDROID_HOME/ndk.
NDK="${ANDROID_NDK_LATEST_HOME:-}"
if [ -z "$NDK" ] || [ ! -d "$NDK" ]; then
  NDK="$(find "$ANDROID_HOME/ndk" -mindepth 1 -maxdepth 1 -type d 2>/dev/null | sort -V | tail -1)"
fi
[ -n "$NDK" ] && [ -d "$NDK" ] || die "no Android NDK found"
log "NDK=$NDK"

SYSROOT="$NDK/toolchains/llvm/prebuilt/linux-x86_64/sysroot"
[ -d "$SYSROOT" ] || die "NDK sysroot missing: $SYSROOT"

# xbuild expects a flattened NDK at ~/.cache/x/Android.ndk, where its root IS
# the sysroot (<ndk>/usr/lib/<triple>/<api>). Symlink it to the standard sysroot.
CACHE_X="${HOME}/.cache/x"
mkdir -p "$CACHE_X"
rm -rf "$CACHE_X/Android.ndk"
ln -s "$SYSROOT" "$CACHE_X/Android.ndk"
log "xbuild NDK -> $CACHE_X/Android.ndk"

# xbuild's Android.sdk: symlink to the real SDK so android.jar is found without a download.
rm -rf "$CACHE_X/Android.sdk"
ln -s "$ANDROID_HOME" "$CACHE_X/Android.sdk"
log "xbuild SDK -> $CACHE_X/Android.sdk"

# `cargo xtask android` checks $ANDROID_HOME/ndk has an entry and adds the NDK
# bin to PATH; make sure a versioned NDK dir exists there too.
mkdir -p "$ANDROID_HOME/ndk"
if [ ! -d "$ANDROID_HOME/ndk/current" ]; then
  ln -s "$NDK" "$ANDROID_HOME/ndk/current" 2>/dev/null || true
fi

# Export linker to GITHUB_ENV when running inside Actions.
NDK_BIN="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"
LINKER="$NDK_BIN/aarch64-linux-android27-clang"
[ -x "$LINKER" ] || LINKER="$(find "$NDK_BIN" -name 'aarch64-linux-android*-clang' -type f | head -1)"
if [ -n "${GITHUB_ENV:-}" ]; then
  {
    echo "ANDROID_HOME=$ANDROID_HOME"
    echo "CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$LINKER"
    echo "PATH=$NDK_BIN:$ANDROID_HOME/platform-tools:$PATH"
  } >> "$GITHUB_ENV"
fi
log "linker=$LINKER"
log "environment ready"
