#!/usr/bin/env python3
"""Simulate the previous icon-only Android baseline in disposable CI copy.

PNG fixture bytes derive from the earlier actual preview D3B7... containing
Tauri default icon. Production source, IDs and signing are not modified.
Call apply before building old QA APK and restore before new QA APK.
"""
import os,re,shutil,sys,json
from pathlib import Path
action, base_arg, backup_arg = sys.argv[1:4]
assert action in {"apply","restore"}
root=Path(base_arg).resolve()
backup=Path(backup_arg).resolve()
temp=Path(os.environ["RUNNER_TEMP"]).resolve()
assert os.getenv("GITHUB_ACTIONS")=="true"
assert root.is_relative_to(temp) and backup.is_relative_to(temp)
assert (root/".ci-android-throwaway").is_file()
app=root/"src-tauri/gen/android/app/src/main"
manifest=app/"AndroidManifest.xml"
densities=("mdpi","hdpi","xhdpi","xxhdpi","xxxhdpi")
adaptive=Path("res/mipmap-anydpi-v26/ic_launcher.xml")
targets=[Path("AndroidManifest.xml"),adaptive]+[Path(f"res/mipmap-{d}/ic_launcher.png") for d in densities]
fixtures=Path(__file__).parent/"fixtures/tauri-preview"
if action=="apply":
    assert not backup.exists(),"fresh backup required"
    for relative in targets:
        p=app/relative
        assert p.is_file(),f"missing candidate source {relative}"
        dest=backup/relative
        dest.parent.mkdir(parents=True,exist_ok=True)
        shutil.copy2(p,dest)
    for d in densities:
        dest=app/f"res/mipmap-{d}/ic_launcher.png"
        fixture=fixtures/f"ic_launcher-{d}.png"
        assert fixture.is_file()
        shutil.copy2(fixture,dest)
    text=manifest.read_text(encoding="utf-8")
    assert 'android:icon="@mipmap/ic_launcher"' in text
    text,n=re.subn(r'\s+android:roundIcon="@mipmap/ic_launcher_round"',"",text,count=1)
    assert n==1
    manifest.write_text(text,encoding="utf-8")
    (app/adaptive).unlink()
    (backup/".icon-preview-backup").write_text("CI synthetic preview only\n")
    print("Old CI icon fixture: actual earlier Tauri PNGs, no adaptive launcher/roundIcon")
else:
    assert (backup/".icon-preview-backup").is_file()
    for relative in targets:
        p=backup/relative
        assert p.is_file()
        shutil.copy2(p,app/relative)
    assert 'android:roundIcon="@mipmap/ic_launcher_round"' in manifest.read_text(encoding="utf-8")
    assert (app/adaptive).is_file()
    print("New CI icon restored from current candidate; production resource unchanged")
