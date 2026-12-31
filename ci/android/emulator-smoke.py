#!/usr/bin/env python3
"""Hosted emulator only. ADB install-replace smoke, NOT PackageInstaller/OTA."""
from pathlib import Path
import os,re,subprocess,sys,time,xml.etree.ElementTree as ET
out=Path(sys.argv[1]).resolve()
assert os.getenv("RUNNER_TEMP") and out.is_relative_to(Path(os.environ["RUNNER_TEMP"]).resolve()),"hosted runner temp only"
PKG="com.familyfinance.ciupgradetest"
NAME="CIUpgradeSynthetic"
PASSWORD="SyntheticOnly2026"
serial=os.environ.get("ANDROID_SERIAL","")
if not serial:
    devices=subprocess.check_output(["adb","devices"],text=True).splitlines()[1:]
    online=[l.split()[0] for l in devices if l.strip() and len(l.split())>=2 and l.split()[1]=="device"]
    assert len(online)==1 and re.fullmatch(r"emulator-\d+",online[0]),"exactly one emulator required"
    serial=online[0]
assert re.fullmatch(r"emulator-\d+",serial),"never target physical device"
def adb(*args,timeout=60):
    return subprocess.check_output(["adb","-s",serial,*args],text=True,timeout=timeout,stderr=subprocess.STDOUT).strip()
assert adb("shell","getprop","ro.kernel.qemu")=="1"
assert int(adb("shell","getprop","ro.build.version.sdk"))>=35
assert PKG not in adb("shell","pm","list","packages",PKG),"CI smoke requires fresh QA app"
def ui():
    # Keep potentially sensitive test recovery text on ephemeral emulator only;
    # do not print the full XML or upload it as an artifact.
    try:
        adb("shell","uiautomator","dump","/data/local/tmp/finanses-ci.xml")
        return list(ET.fromstring(adb("shell","cat","/data/local/tmp/finanses-ci.xml")).iter("node"))
    except (subprocess.SubprocessError,ET.ParseError):
        return []
def label(n): return " ".join((n.get("text",""),n.get("content-desc",""))).strip()
def find(pred,seconds=75,what="control"):
    end=time.monotonic()+seconds
    while time.monotonic()<end:
        for n in ui():
            if pred(n): return n
        time.sleep(1)
    raise AssertionError("Missing "+what)
def text(s,seconds=75):
    return find(lambda n:s==label(n) or s in label(n),seconds,s)
def tap(n):
    x1,y1,x2,y2=map(int,re.findall(r"\d+",n.get("bounds","")))
    assert x2>x1 and y2>y1
    adb("shell","input","tap",str((x1+x2)//2),str((y1+y2)//2))
def edit(password=False):
    return find(lambda n:n.get("class")=="android.widget.EditText" and (n.get("password")=="true")==password,what="password field" if password else "name field")
def type_into(n,value):
    tap(n)
    adb("shell","input","text",value)
    # Back removes keyboard; it is not used to navigate away from login.
    if "mInputShown=true" in adb("shell","dumpsys","input_method"):
        adb("shell","input","keyevent","KEYCODE_BACK")
def install(file,replace=False):
    args=["install"]+(["-r"] if replace else [])+[str(out/file)]
    assert "Success" in adb(*args,timeout=180)
def launch():
    adb("shell","am","start","-W","-n",PKG+"/.MainActivity")
def version(v):
    assert f"versionName={v}" in adb("shell","dumpsys","package",PKG)
def dashboard():
    text("Панель управления",120)
def verify_profile():
    tap(find(lambda n:label(n)==NAME[0],what="synthetic profile avatar"))
    text(NAME)
    text("@owner")
install("old.apk");version("9.0.0")
subprocess.run([sys.executable,"ci/android/launcher-icon-refresh.py",str(out),"before"],check=True)
launch()
text("Ваше имя")
type_into(edit(),NAME)
type_into(edit(True),PASSWORD)
tap(text("Создать хранилище"))
text("Ключ восстановления",120)
tap(text("Ключ сохранён, продолжить"))
dashboard()
verify_profile()
adb("shell","am","force-stop",PKG)
install("new.apk",True);version("9.0.1");launch()
text("Забыли пароль?")
type_into(edit(True),PASSWORD)
# Match exact button, not unrelated explanatory text.
tap(find(lambda n:label(n)=="Открыть",what="unlock button"))
dashboard()
verify_profile()
# Verify no new onboarding form appeared.
assert not any("Ваше имя" in label(n) for n in ui())
adb("shell","am","force-stop",PKG)
adb("shell","rm","-f","/data/local/tmp/finanses-ci.xml")
with (out/"verification.txt").open("a",encoding="utf-8") as f:
    f.write("\nHosted Android API "+adb("shell","getprop","ro.build.version.sdk")+
            " x86_64: synthetic encrypted vault 9.0.0 created; same-signer install -r 9.0.1; old password opened dashboard and preserved synthetic profile name. PASS.\n")
print("PASS: hosted Android same-signer replacement and old encrypted vault open.")
subprocess.run([sys.executable,"ci/android/launcher-icon-refresh.py",str(out),"after"],check=True)


