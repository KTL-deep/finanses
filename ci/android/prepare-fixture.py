#!/usr/bin/env python3
"""Rewrite only a CI throwaway source copy; no production signing or update network."""
import json,re,sys
from pathlib import Path
root=Path(sys.argv[1]).resolve()
version=sys.argv[2]
assert re.fullmatch(r"9\.0\.[01]",version)
assert (root/".ci-android-throwaway").is_file(), "not a disposable CI source copy"
tauri=root/"src-tauri"
cfg=tauri/"tauri.conf.json"
c=json.loads(cfg.read_text(encoding="utf-8"))
old="com.familyfinance.local"; new="com.familyfinance.ciupgradetest"
assert c["identifier"] in (old,new)
c["identifier"]=new; c["productName"]="Finanses CI QA"; c["version"]=version
for window in c.get("app",{}).get("windows",[]): window["title"]="Finanses CI QA"
cfg.write_text(json.dumps(c,ensure_ascii=False,indent=2)+"\n",encoding="utf-8")
cargo=tauri/"Cargo.toml"
s=cargo.read_text(encoding="utf-8")
s,n=re.subn(r'(?m)^version = "[^"]+"$',f'version = "{version}"',s,count=1)
assert n==1; cargo.write_text(s,encoding="utf-8")
lock=tauri/"Cargo.lock"
s=lock.read_text(encoding="utf-8")
s,n=re.subn(r'(\[\[package\]\]\nname = "finanses-local"\nversion = ")[^"]+(")',rf'\g<1>{version}\2',s,count=1)
assert n==1; lock.write_text(s,encoding="utf-8")
src=tauri/"src"/"update.rs"
s=src.read_text(encoding="utf-8").replace(old,new)
s,n=re.subn(r'const FEED: Option<&str> = (?:Some\([\s\S]*?\)|None);','const FEED: Option<&str> = None;',s,count=1)
assert n==1
src.write_text(s,encoding="utf-8")
android=tauri/"gen"/"android"/"app"
for p in [android/"build.gradle.kts",*sorted((android/"src"/"main").rglob("*.kt")),*sorted((android/"src"/"main").rglob("*.xml"))]:
    s=p.read_text(encoding="utf-8")
    n=s.replace(old,new)
    if p.name=="strings.xml": n=n.replace('"Finanses"','"Finanses CI QA"')
    if n!=s: p.write_text(n,encoding="utf-8")
pkg=android/"src"/"main"/"java"/"com"/"familyfinance"
if (pkg/"local").exists():
    assert not (pkg/"ciupgradetest").exists()
    (pkg/"local").rename(pkg/"ciupgradetest")
assert (pkg/"ciupgradetest"/"MainActivity.kt").is_file()
print("CI test identity",new,version,"production update feed disabled")

