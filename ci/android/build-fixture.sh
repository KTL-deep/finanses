#!/usr/bin/env bash
# Run only on a fresh hosted CI runner. Ephemeral key, never publication.
set -euo pipefail
repo="$(git rev-parse --show-toplevel)"
work="${1:?pass a fresh absolute work directory under RUNNER_TEMP}"
: "${RUNNER_TEMP:?hosted runner required}"
: "${ANDROID_HOME:?Android SDK required}"
: "${NDK_HOME:?Android NDK required}"
[[ "$work" == "$RUNNER_TEMP/"* && ! -e "$work" ]]
mkdir -p "$work/out" "$work/src"
git -C "$repo" archive HEAD | tar -x -C "$work/src"
touch "$work/src/.ci-android-throwaway"
export FIN_APK_KEYSTORE="$work/test-only.p12"
export FIN_APK_PASSWORD="ci-ephemeral-signing-only"
# A fixed disposable password, random fresh private key. Never upload keystore.
umask 077
trap 'rm -f -- "$FIN_APK_KEYSTORE"; unset FIN_APK_PASSWORD' EXIT
keytool -genkeypair -storetype PKCS12 -keystore "$FIN_APK_KEYSTORE" \
  -storepass "$FIN_APK_PASSWORD" -keypass "$FIN_APK_PASSWORD" -alias finanses-local \
  -dname "CN=Finanses CI Disposable Upgrade Fixture" -keyalg RSA -keysize 2048 -validity 2
cd "$work/src"
chmod +x src-tauri/gen/android/gradlew
npm ci
export CARGO_TARGET_DIR="$work/cargo-target"
build_one () {
  python3 "$repo/ci/android/prepare-fixture.py" "$work/src" "$1"
  if [[ "$1" == 9.0.0 ]]; then
    python3 "$repo/ci/android/baseline-icon.py" apply "$work/src" "$work/icon-original"
  else
    python3 "$repo/ci/android/baseline-icon.py" restore "$work/src" "$work/icon-original"
  fi
  # Tauri beforeBuildCommand performs a fresh npm run build.
  ./node_modules/.bin/tauri android build --target x86_64 --apk
  local built=src-tauri/gen/android/app/build/outputs/apk/universal/release/app-universal-release.apk
  test -s "$built"
  cp "$built" "$work/out/$2.apk"
}
build_one 9.0.0 old
build_one 9.0.1 new
# Same cert on both; exact package/version and one emulator ABI.
bt="$ANDROID_HOME/build-tools/35.0.0"
{
  for name in old new; do
    "$bt/apksigner" verify --verbose --print-certs "$work/out/$name.apk"
    "$bt/aapt" dump badging "$work/out/$name.apk" | grep -E '^package:|^native-code:'
    "$bt/aapt" dump badging "$work/out/$name.apk" | grep "package: name='com.familyfinance.ciupgradetest'" >/dev/null
  done
  sha256sum "$work/out/old.apk" "$work/out/new.apk"
} > "$work/out/verification.txt"
old_cert=$("$bt/apksigner" verify --print-certs "$work/out/old.apk" | grep 'certificate SHA-256 digest:')
new_cert=$("$bt/apksigner" verify --print-certs "$work/out/new.apk" | grep 'certificate SHA-256 digest:')
[[ -n "$old_cert" && "$old_cert" == "$new_cert" ]]
grep -q "versionName='9.0.0'" "$work/out/verification.txt"
grep -q "versionName='9.0.1'" "$work/out/verification.txt"
echo "Same disposable signer, two isolated QA versions verified."


