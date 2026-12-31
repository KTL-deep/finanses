#!/usr/bin/env bash
# Manual-only hosted runner. NO private key, NO signature, NO publishing.
set -euo pipefail
repo="$(git rev-parse --show-toplevel)"
work="${1:?pass a fresh absolute directory under RUNNER_TEMP}"
: "${RUNNER_TEMP:?hosted runner required}"
: "${GITHUB_ACTIONS:?GitHub Actions required}"
: "${EXPECTED_SOURCE_SHA:?exact source SHA required}"
: "${EXPECTED_VERSION:?version required}"
: "${ANDROID_HOME:?Android SDK required}"
: "${NDK_HOME:?Android NDK required}"
[[ "$GITHUB_ACTIONS" == true ]]
[[ "$work" == "$RUNNER_TEMP/"* && ! -e "$work" ]]
[[ "$EXPECTED_SOURCE_SHA" =~ ^[0-9a-f]{40}$ ]]
[[ "$(git -C "$repo" rev-parse HEAD)" == "$EXPECTED_SOURCE_SHA" ]]
[[ "$GITHUB_SHA" == "$EXPECTED_SOURCE_SHA" ]]
# Only committed source is built. Never copy a working tree or local secrets.
unset FIN_APK_KEYSTORE FIN_APK_PASSWORD
mkdir -p "$work/src" "$work/out"
git -C "$repo" archive "$EXPECTED_SOURCE_SHA" | tar -x -C "$work/src"
cd "$work/src"
# Set release signingConfig explicitly null in this disposable copy. Do not edit committed production configuration.
python3 - <<'PY'
import os,json,pathlib,re,tomllib
v=os.environ['EXPECTED_VERSION']; assert re.fullmatch(r'(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)',v)
major,minor,patch=map(int,v.split('.')); assert minor<1000 and patch<1000 and 1<=major*1000000+minor*1000+patch<=2100000000
cfg=json.loads(pathlib.Path('src-tauri/tauri.conf.json').read_text())
assert cfg['identifier']=='com.familyfinance.local' and cfg['version']==v
assert json.loads(pathlib.Path('package.json').read_text())['version']==v
assert tomllib.loads(pathlib.Path('src-tauri/Cargo.toml').read_text())['package']['version']==v
p=pathlib.Path('src-tauri/gen/android/app/build.gradle.kts')
t=p.read_text(); old='signingConfig = signingConfigs.getByName("releaseLocal")'; assert t.count(old)==1
p.write_text(t.replace(old,'signingConfig = null'),encoding='utf-8')
PY
chmod +x src-tauri/gen/android/gradlew
npm ci
./node_modules/.bin/tauri android build --target aarch64 x86_64 --apk --ci
bt="$ANDROID_HOME/build-tools/35.0.0"
apk_dir=src-tauri/gen/android/app/build/outputs/apk/universal/release
mapfile -t candidates < <(find "$apk_dir" -maxdepth 1 -type f -name '*.apk' -print)
[[ "${#candidates[@]}" == 1 ]]
# zipalign MUST precede local signing. Use 16KiB page alignment for uncompressed .so files.
out="$work/out/Finanses-Android-${EXPECTED_VERSION}-UNSIGNED.apk"
"$bt/zipalign" -P 16 -f 4 "${candidates[0]}" "$out"
"$bt/zipalign" -c -P 16 4 "$out"
if "$bt/apksigner" verify "$out" >/dev/null 2>&1; then
  echo 'ERROR: candidate unexpectedly signed'; exit 1
fi
"$bt/aapt" dump badging "$out" > "$work/out/badging.txt"
"$bt/aapt" dump xmltree "$out" AndroidManifest.xml > "$work/manifest.txt"
python3 "$repo/ci/android/verify-unsigned-candidate.py" "$work/out" "$work/manifest.txt"
echo 'Verified unsigned aligned candidate. Sign only with existing production key locally.'

