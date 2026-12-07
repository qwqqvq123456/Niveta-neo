#!/usr/bin/env bash
# zipalign + apksigner the APK produced by `cargo xtask android build --release`.
# Signing material comes from GitHub Actions secrets (base64 JKS + passwords).
set -euo pipefail

log() { printf '\033[36m[sign]\033[0m %s\n' "$*"; }
die() { printf '\033[31m[sign]\033[0m %s\n' "$*" >&2; exit 1; }

APK_IN="${1:-target/x/release/android/niveta-android.apk}"
APK_OUT="${2:-niveta-neo-android-arm64.apk}"
BUILD_TOOLS="${BUILD_TOOLS:-${ANDROID_HOME:-}/build-tools/35.0.0}"

[ -f "$APK_IN" ] || die "APK not found: $APK_IN"
[ -x "$BUILD_TOOLS/zipalign" ] || die "zipalign not found under $BUILD_TOOLS"
[ -x "$BUILD_TOOLS/apksigner" ] || die "apksigner not found under $BUILD_TOOLS"
: "${SIGNING_KEYSTORE:?SIGNING_KEYSTORE is required}"
: "${SIGNING_STOREPASS:?SIGNING_STOREPASS is required}"
: "${SIGNING_KEYPASS:?SIGNING_KEYPASS is required}"
: "${SIGNING_ALIAS:?SIGNING_ALIAS is required}"

TMPDIR_SIGN="$(mktemp -d)"
trap 'rm -rf "$TMPDIR_SIGN"' EXIT

log "decoding keystore"
printf '%s' "$SIGNING_KEYSTORE" | base64 -d > "$TMPDIR_SIGN/signing.jks"

log "zipalign"
"$BUILD_TOOLS/zipalign" -f -p 4 "$APK_IN" "$TMPDIR_SIGN/aligned.apk"

log "apksigner"
"$BUILD_TOOLS/apksigner" sign \
  --ks "$TMPDIR_SIGN/signing.jks" \
  --ks-key-alias "$SIGNING_ALIAS" \
  --ks-pass "pass:$SIGNING_STOREPASS" \
  --key-pass "pass:$SIGNING_KEYPASS" \
  --v1-signing-enabled true \
  --v2-signing-enabled true \
  --v3-signing-enabled true \
  "$TMPDIR_SIGN/aligned.apk"

cp "$TMPDIR_SIGN/aligned.apk" "$APK_OUT"
log "verifying signature"
"$BUILD_TOOLS/apksigner" verify --print-certs "$APK_OUT"
sha256sum "$APK_OUT" | tee "${APK_OUT}.sha256"
log "signed APK -> $APK_OUT"
