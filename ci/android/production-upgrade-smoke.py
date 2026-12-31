#!/usr/bin/env python3
"""Actual published APK -> signed candidate, fresh hosted Android emulator only.
No repository writes, private signing key, external finance accounts or user data.
"""
import hashlib,json,os,re,subprocess,sys,time,xml.etree.ElementTree as ET
from pathlib import Path

PKG="com.familyfinance.local"
CERT="1b087efe01cbac72df45ee85fa38d616aa588baf51886903cafe458da3e2b41c"
STABLE_SHA="26ae1de2e22f0153e18fffc9594cdfb22f5bc47680e084a558031fa18aa34310"
NAME="CIUpgradeSynthetic"
PASSWORD="SyntheticOnly2026"
ITEM="CIUpgradeBread2026"
AMOUNT="731"
assert os.getenv("GITHUB_ACTIONS")=="true", "hosted GitHub Actions only"
temp=Path(os.environ["RUNNER_TEMP"]).resolve()
out=Path(sys.argv[1]).resolve(); candidate=Path(sys.argv[2]).resolve()
candidate_sha=sys.argv[3].lower()
assert out.is_relative_to(temp) and candidate.is_relative_to(temp)
assert re.fullmatch(r"[a-f0-9]{64}",candidate_sha)
stable=out/"stable.apk"
assert stable.is_file() and candidate.is_file()
bt=Path(os.environ["ANDROID_HOME"])/"build-tools"/"35.0.0"

def run(*args,timeout=60):
    return subprocess.check_output([str(x) for x in args],text=True,timeout=timeout,stderr=subprocess.STDOUT).strip()

def apk_check(path,sha,version,code):
    assert hashlib.file_digest(path.open("rb"),"sha256").hexdigest()==sha,"APK hash mismatch"
    certs=run(bt/"apksigner","verify","--print-certs",path)
    got=re.findall(r"certificate SHA-256 digest:\s*([a-fA-F0-9]{64})",certs)
    assert got==[CERT], "Unexpected or additional signing certificate"
    badging=run(bt/"aapt","dump","badging",path)
    expected=f"package: name='{PKG}' versionCode='{code}' versionName='{version}'"
    assert expected in badging,"Unexpected package or version"
    assert "native-code: 'arm64-v8a' 'x86_64'" in badging,"Universal APK required"
    return {"package":PKG,"version":version,"versionCode":code,"sha256":sha,"signer":CERT}
old_proof=apk_check(stable,STABLE_SHA,"2.0.0",2000000)
new_proof=apk_check(candidate,candidate_sha,"2.0.1",2000001)

serial=os.environ.get("ANDROID_SERIAL","")
if not serial:
    devices=run("adb","devices").splitlines()[1:]
    online=[l.split()[0] for l in devices if len(l.split())>=2 and l.split()[1]=="device"]
    assert len(online)==1
    serial=online[0]
assert re.fullmatch(r"emulator-\d+",serial),"never target physical device"
def adb(*args,timeout=60):return run("adb","-s",serial,*args,timeout=timeout)
assert adb("shell","getprop","ro.kernel.qemu")=="1"
assert int(adb("shell","getprop","ro.build.version.sdk"))>=35
assert PKG not in adb("shell","pm","list","packages",PKG),"fresh emulator required"
# Offline only: stop real production auto-update checks and prevent network
# requests while working with synthetic values. Emulator is disposable.
adb("shell","cmd","connectivity","airplane-mode","enable")
assert adb("shell","settings","get","global","airplane_mode_on")=="1"
size=re.findall(r"(\d+)x(\d+)",adb("shell","wm","size"))
assert size
w,h=map(int,size[-1])
XML="/data/local/tmp/finanses-prod-qa.xml"

def ui():
    try:
        adb("shell","uiautomator","dump",XML)
        return list(ET.fromstring(adb("shell","cat",XML)).iter("node"))
    except (subprocess.SubprocessError,ET.ParseError):
        return []
def label(n):return " ".join((n.get("text",""),n.get("content-desc",""))).strip()
def bounds(n):
    v=list(map(int,re.findall(r"\d+",n.get("bounds",""))))
    return v if len(v)==4 and v[2]>v[0] and v[3]>v[1] else None
def visible(n):return bounds(n) is not None
def find(pred,seconds=75,what="control"):
    end=time.monotonic()+seconds
    while time.monotonic()<end:
        for n in ui():
            if visible(n) and pred(n):return n
        time.sleep(1)
    raise AssertionError("Missing "+what)
def text(s,seconds=75):return find(lambda n:s.casefold() in label(n).casefold(),seconds,s)
def exact(s,seconds=75):return find(lambda n:label(n)==s,seconds,s)
def tap(n):
    x1,y1,x2,y2=bounds(n)
    adb("shell","input","tap",str((x1+x2)//2),str((y1+y2)//2))
def edit(password=False):
    return find(lambda n:n.get("class")=="android.widget.EditText" and (n.get("password")=="true")==password,what="password field" if password else "name field")
def type_into(n,value):
    tap(n);adb("shell","input","text",value)
    if "mInputShown=true" in adb("shell","dumpsys","input_method"):
        adb("shell","input","keyevent","KEYCODE_BACK")
def install(file,replace=False):
    args=["install"]+(["-r"] if replace else [])+[str(file)]
    assert "Success" in adb(*args,timeout=180)
def launch():adb("shell","am","start","-W","-n",PKG+"/.MainActivity")
def version(v,c):
    info=adb("shell","dumpsys","package",PKG)
    assert f"versionName={v}" in info and f"versionCode={c}" in info
def dashboard():
    exact("Обзор",120);text("Еда",30)
def verify_profile():
    tap(exact(NAME[0]));text(NAME);text("@owner")
    # Dismiss the web dropdown by tapping an unoccupied left margin;
    # no finance operation or submit control is selected.
    adb("shell","input","tap",str(int(w*.035)),str(int(h*.24)))
    dashboard()
def unlock():
    launch();text("Забыли пароль?")
    type_into(edit(True),PASSWORD);tap(exact("Открыть"));dashboard()
def swipe(up=True):
    ys,ye=(.77,.33) if up else (.30,.72)
    adb("shell","input","swipe",str(w//2),str(int(h*ys)),str(w//2),str(int(h*ye)),"470")
    time.sleep(.8)
def scrolling(pred,what):
    # Avoid horizontal tab gestures; find visible control or scroll down.
    for _ in range(10):
        for n in ui():
            if visible(n) and pred(n):return n
        swipe()
    raise AssertionError("Missing scrolled control: "+what)
def grocery_tab():
    # If profile dropdown is open, first tab tap may just dismiss it.
    for _ in range(3):
        tap(find(lambda n:(label(n)=="Еда" or re.fullmatch(r"Еда\s+\d+",label(n)) is not None) and bounds(n)[1]>h*.74,what="bottom food tab"))
        try:
            text("Выделено на продукты",8)
            return
        except AssertionError: pass
    raise AssertionError("Food tab did not become visible")
def placeholder_edit(prefix):
    # WebView accessibility normally exposes placeholder as text/hint. If it
    # does not, use only the visibly identified purchase form's ordered inputs.
    for _ in range(10):
        nodes=ui()
        edits=[n for n in nodes if visible(n) and n.get("class")=="android.widget.EditText"]
        for n in edits:
            if prefix.lower() in label(n).lower():return n
        heading=next((n for n in nodes if visible(n) and "Добавить покупку" in label(n)),None)
        if heading is not None:
            candidates=sorted((n for n in edits if bounds(n)[1]>bounds(heading)[1]),key=lambda n:bounds(n)[1])
            if prefix=="Магазин / Товар" and len(candidates)>=2:return candidates[0]
            if prefix=="Сумма":
                for i,n in enumerate(candidates[:-1]):
                    if label(n)==ITEM:return candidates[i+1]
        swipe()
    raise AssertionError("Missing verified purchase field: "+prefix)
def record_visible():
    # Search through the page, reveal completed purchases if hidden, and
    # require the saved non-editable item (not merely text typed into form).
    record=None
    for _ in range(12):
        nodes=ui()
        show=next((n for n in nodes if visible(n) and "Показать все" in label(n)),None)
        if show is not None:
            tap(show);time.sleep(.8);continue
        record=next((n for n in nodes if visible(n) and n.get("class")!="android.widget.EditText" and label(n)==ITEM),None)
        if record is not None:break
        swipe()
    assert record is not None,"saved synthetic purchase missing"
    # Amount may be in the horizontally scrollable table or summary. Check
    # the exact amount rendered on screen separately (not a typed field).
    amount=next((n for n in ui() if n.get("class")!="android.widget.EditText" and AMOUNT in label(n)),None)
    if amount is None:
        for _ in range(9):swipe(False)
        amount=text(AMOUNT,30)
    assert amount is not None
def create_record():
    grocery_tab()
    type_into(placeholder_edit("Магазин / Товар"),ITEM)
    type_into(placeholder_edit("Сумма"),AMOUNT)
    tap(scrolling(lambda n:label(n)=="Добавить","add synthetic purchase"))
    # wait for asynchronous vault save; confirm item visible before any replacement.
    time.sleep(4)
    record_visible()

try:
    install(stable);version("2.0.0",2000000);launch()
    text("Ваше имя");type_into(edit(),NAME);type_into(edit(True),PASSWORD)
    tap(text("Создать хранилище"));text("Ключ восстановления",120)
    tap(text("Ключ сохранён, продолжить"));dashboard()
    verify_profile();create_record()
    adb("shell","am","force-stop",PKG)
    # Verify a true cold open on 2.0.0 before replacement: data was on disk.
    unlock();verify_profile();grocery_tab();record_visible()
    adb("shell","am","force-stop",PKG)
    install(candidate,True);version("2.0.1",2000001)
    unlock();verify_profile();grocery_tab();record_visible()
    assert not any("Ваше имя" in label(n) for n in ui())
    adb("shell","am","force-stop",PKG)
    proof={
        "actual_production_signatures":True,"stable":old_proof,"candidate":new_proof,
        "emulator_api":int(adb("shell","getprop","ro.build.version.sdk")),
        "device":serial,"offline":True,"stable_cold_reopen":True,
        "upgrade_install_replace":True,"old_password":True,"profile_name_and_role":True,
        "synthetic_grocery_item_and_amount":True,"scope":"hosted x86_64 emulator; adb install -r, not in-app OTA / real handset"
    }
    (out/"production-upgrade-proof.json").write_text(json.dumps(proof,indent=2)+"\n",encoding="utf-8")
    print("PASS: verified production-signed v2.0.0 -> 2.0.1 update; encrypted synthetic vault, profile and grocery item survive.")
finally:
    adb("shell","rm","-f",XML)
