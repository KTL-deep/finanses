#!/usr/bin/env python3
"""Capture actual launcher-rendered CI APK icon, after emulator-smoke.py succeeds.

Hosted GitHub Actions only. No local UI, no real device, no profile screen
screenshots. Output includes a launcher screenshot and icon accessibility bounds;
the visual icon must still be inspected by a human (no automated design claim).
"""
import json, os, re, subprocess, sys, time
from pathlib import Path
import xml.etree.ElementTree as ET

PKG = "com.familyfinance.local"
LABEL = "Finanses"
out = Path(sys.argv[1]).resolve()
phase="after"
assert phase in {"before","after"}
version="2.0.1"
assert os.getenv("GITHUB_ACTIONS") == "true", "hosted GitHub Actions required"
assert os.getenv("RUNNER_TEMP") and out.is_relative_to(Path(os.environ["RUNNER_TEMP"]).resolve()), "runner temp only"
proof=json.loads((out/"production-upgrade-proof.json").read_text(encoding="utf-8"))
assert proof["upgrade_install_replace"] and proof["profile_name_and_role"] and proof["synthetic_grocery_item_and_amount"]
assert proof["candidate"]["package"]==PKG and proof["candidate"]["version"]==version
serial = os.environ.get("ANDROID_SERIAL","")
if not serial:
    lines = subprocess.check_output(["adb","devices"],text=True).splitlines()[1:]
    online = [v.split()[0] for v in lines if len(v.split())>=2 and v.split()[1]=="device"]
    assert len(online)==1, "exactly one online emulator required"
    serial = online[0]
assert re.fullmatch(r"emulator-\d+", serial), "physical device forbidden"

def adb(*args, binary=False, timeout=60):
    return subprocess.check_output(["adb","-s",serial,*args],text=not binary,timeout=timeout,stderr=subprocess.PIPE)

assert adb("shell","getprop","ro.kernel.qemu").strip()=="1"
assert int(adb("shell","getprop","ro.build.version.sdk").strip()) >= 35
assert f"versionName={version}" in adb("shell","dumpsys","package",PKG)
adb("shell","am","force-stop",PKG)
home = adb("shell","cmd","package","resolve-activity","--brief","-a","android.intent.action.MAIN","-c","android.intent.category.HOME").strip().splitlines()[-1]
launcher = home.split("/",1)[0]
assert launcher in {"com.google.android.apps.nexuslauncher","com.android.launcher3","com.google.android.googlequicksearchbox"}, "Unexpected launcher; no screenshot captured."
adb("shell","am","start","-W","-a","android.intent.action.MAIN","-c","android.intent.category.HOME")
size = re.findall(r"(\d+)x(\d+)", adb("shell","wm","size"))
assert size
w,h = map(int,size[-1])
xml_path = "/data/local/tmp/finanses-prod-qa-launcher.xml"

def nodes():
    try:
        adb("shell","uiautomator","dump",xml_path)
        return list(ET.fromstring(adb("shell","cat",xml_path)).iter("node"))
    except (subprocess.SubprocessError, ET.ParseError):
        return []

def normalize(s):
    return " ".join(s.split())

def locate(seconds=15,package=launcher):
    until = time.monotonic()+seconds
    while time.monotonic()<until:
        for node in nodes():
            if node.get("package") != package:
                continue
            texts = [normalize(node.get("text","")),normalize(node.get("content-desc",""))]
            # Exact app name, not merely a generic finance icon or search result.
            if LABEL in texts:
                xy = list(map(int,re.findall(r"\d+",node.get("bounds",""))))
                if len(xy)==4 and xy[2]>xy[0] and xy[3]>xy[1] and 0<=xy[0]<xy[2]<=w and 0<=xy[1]<xy[3]<=h:
                    return xy
        time.sleep(1)
    return None

try:
    bounds = locate(7)
    if bounds is None:
        # Open all apps. On API35 launcher the swipe starts above nav bar.
        adb("shell","input","swipe",str(w//2),str(int(h*.89)),str(w//2),str(int(h*.18)),"500")
        bounds = locate(16)
    for _ in range(3):
        if bounds is not None:
            break
        adb("shell","input","swipe",str(w//2),str(int(h*.80)),str(w//2),str(int(h*.27)),"450")
        bounds = locate(8)
    assert bounds is not None, "QA app label not found on launcher; capture failed"
    # Re-observe just before capture: avoid app/profile screen or system popup.
    assert locate(5) == bounds,"launcher position changed; refusing screenshot"
    png = adb("exec-out","screencap","-p",binary=True)
    assert png.startswith(b"\x89PNG\r\n\x1a\n") and len(png)>10000
    (out/f"launcher-icon-{phase}.png").write_bytes(png)
    (out/f"launcher-icon-{phase}-bounds.json").write_text(json.dumps({
        "package":PKG,"version":version,"label":LABEL,"launcher":launcher,
        "display_size":[w,h],"accessibility_bounds":bounds,
        "scope":"Actual hosted-emulator launcher rendering; human visual inspection required"
    },indent=2)+"\n",encoding="utf-8")
    # Android App Info uses PackageManager icon, independent evidence from the launcher cache.
    adb("shell","am","start","-W","-a","android.settings.APPLICATION_DETAILS_SETTINGS","-d","package:"+PKG)
    info_bounds=locate(20,package="com.android.settings")
    assert info_bounds is not None, "QA app label not found in Android App Info"
    assert locate(5,package="com.android.settings")==info_bounds
    info=adb("exec-out","screencap","-p",binary=True)
    assert info.startswith(b"\x89PNG\r\n\x1a\n") and len(info)>10000
    (out/f"app-info-icon-{phase}.png").write_bytes(info)
    with (out/"production-icon-evidence.txt").open("a",encoding="utf-8") as f:
        f.write(f"Icon evidence {phase}: {PKG} {version}; exact launcher and Settings App Info labels located and captured. Human visual comparison required.\n")
    print(f"PASS: synthetic app launcher and App Info icon captured ({phase}), no profile screenshots.")
finally:
    adb("shell","rm","-f",xml_path)
