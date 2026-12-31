# Android CI upgrade fixture

Run `bash ci/android/build-fixture.sh "$RUNNER_TEMP/finanses-android-qa"`, then run
`python3 ci/android/emulator-smoke.py "$RUNNER_TEMP/finanses-android-qa/out"`
inside a fresh headless API 35 x86_64 emulator (e.g. android-emulator-runner).
Requires Node 24, JDK 21, Tauri Linux build prerequisites, Rust x86_64-linux-android,
SDK 36 / build-tools 35.0.0, NDK 28.2.13676358, git, Python 3, KVM.
Set NDK_HOME. No actual user devices, app databases, Nextcloud, signing keys or
GitHub release permissions are used. Build versions 9.0.0 and 9.0.1
use a generated disposable private key, isolated applicationId
com.familyfinance.ciupgradetest, a disabled updater feed and only tracked files.
APK signature and version are validated. The emulator creates a synthetic
encrypted profile, replaces the package with adb install -r, verifies version
and opens the existing vault with its old password. The only uploadable files
are out/verification.txt and the optional explicitly labelled QA APKs;
never upload the staging tree, key, XML, logcat or emulator image.

This is an actual same-signer install-replace and vault persistence smoke,
not a test of the app's HTTPS/Ed25519 updater, OS permission toggle,
PackageInstaller UI, real-device ARM64, physical hardware or Nextcloud.
Those gates require separate testing. Do not claim hosted PASS until the first
GitHub Actions run really succeeds. UI locators depend on Android accessibility
and Russian labels; if initial failure occurs, diagnose in the disposable
runner only, without collecting profile credentials/recovery text.

