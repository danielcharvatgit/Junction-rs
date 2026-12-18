"""End-to-end test of junction-rs-<version>.apk on an Android emulator (see run.sh)."""
import re
import subprocess
import sys
import time

APK = sys.argv[1]
VERSION = re.search(r"junction-rs-(.+)\.apk$", APK).group(1)
PKG = "re.sonny.Junction"
CHOOSER = f"{PKG}/re.sonny.junction.ChooserActivity"
MAIN = f"{PKG}/re.sonny.junction.MainActivity"
fails = []


def sh(cmd, check=False):
    r = subprocess.run(["adb", "shell", cmd], capture_output=True, text=True)
    if check and r.returncode:
        raise SystemExit(f"adb shell {cmd}: {r.stderr}")
    return r.stdout


def ok(cond, what):
    print(("PASS " if cond else "FAIL ") + what, flush=True)
    if not cond:
        fails.append(what)


def ui():
    for _ in range(5):
        sh("uiautomator dump /sdcard/ui.xml >/dev/null 2>&1")
        xml = sh("cat /sdcard/ui.xml")
        if "<hierarchy" in xml:
            return xml
        time.sleep(1)
    return ""


def nodes(xml):
    return [dict(re.findall(r'([\w-]+)="([^"]*)"', n)) for n in re.findall(r"<node [^>]*>", xml)]


def focused(xml):
    f = [n for n in nodes(xml) if n.get("focused") == "true"]
    if not f:
        return None
    n = f[-1]
    return n.get("content-desc") or n.get("text") or n.get("class")


def resumed():
    out = sh("dumpsys activity activities")
    m = re.search(r"(?:topResumedActivity|mResumedActivity)[^\n]*?(\S+/\S+)", out)
    return m.group(1) if m else ""


def key(code, meta=None):
    sh(f"input keyevent {'--longpress ' if False else ''}{code}" if not meta else f"input keycombination {meta} {code}")
    time.sleep(0.8)


subprocess.run(["adb", "wait-for-device"], check=True)
for _ in range(240):
    if sh("getprop sys.boot_completed").strip() == "1":
        break
    time.sleep(2)
else:
    raise SystemExit("emulator did not boot")
time.sleep(5)
sh("settings put global window_animation_scale 0; settings put global transition_animation_scale 0; settings put global animator_duration_scale 0")
sh("input keyevent 82")
r = subprocess.run(["adb", "install", "-r", APK], capture_output=True, text=True)
ok("Success" in r.stdout, f"install ({r.stdout.strip()} {r.stderr.strip()})")
browsers = sh("pm query-activities --brief -a android.intent.action.VIEW -c android.intent.category.BROWSABLE -d https://example.org/")
print("browsers on the device:\n" + browsers)

# 1. Opened link -> chooser with the link, apps listed, own app excluded.
sh(f"am start -W -a android.intent.action.VIEW -d https://example.org/a?b=1 -n {CHOOSER}")
time.sleep(2)
xml = ui()
ok("re.sonny.junction.ChooserActivity" in resumed(), f"chooser resumed ({resumed()})")
texts = [n.get("text") for n in nodes(xml)]
ok("https://example.org/a?b=1" in texts, "location field shows the link")
descs = [n.get("content-desc") for n in nodes(xml)]
ok("Copy to Clipboard" in descs and "Close" in descs, "copy and close buttons")
ok("Junction Rust" not in descs, "Junction Rust does not offer itself")
tiles = [n for n in nodes(xml) if n.get("class") == "android.widget.LinearLayout" and n.get("focusable") == "true" and n.get("clickable") == "true"]
print("tiles:", [t.get("content-desc") for t in tiles])
ok(len(tiles) >= 1, "at least one app tile (a browser on the device)")

# 2. Keyboard navigation (DoD G4 parity: Tab through all, arrows within/between groups).
# Touch mode shows no focus until a key is pressed; the first Tab then
# leaving the last (only) tile for the location shows where focus started.
seq = []
for _ in range(len(tiles) + 3):
    key("KEYCODE_TAB")
    seq.append(focused(ui()))
print("Tab sequence:", seq)
expected = [t.get("content-desc") for t in tiles[1:]] + ["https://example.org/a?b=1", "Copy to Clipboard", "Close", tiles[0].get("content-desc") if tiles else None]
ok(seq == expected, f"Tab visits tiles, location, copy, close and wraps (expected {expected})")
key("KEYCODE_TAB", "KEYCODE_SHIFT_LEFT")
ok(focused(ui()) == "Close", "Shift+Tab goes back (first tile -> close)")
key("KEYCODE_DPAD_RIGHT")
ok(focused(ui()) == "https://example.org/a?b=1", "Right wraps in window elements (close -> location)")
key("KEYCODE_DPAD_DOWN")
ok(focused(ui()) == (tiles[0].get("content-desc") if tiles else None), "Down: window elements -> tiles")
key("KEYCODE_DPAD_UP")
ok(focused(ui()) == "https://example.org/a?b=1", "Up: tiles -> window elements (location)")
key("KEYCODE_DPAD_LEFT")
ok(focused(ui()) == "https://example.org/a?b=1", "Left inside the text (caret at end) stays in the field")

# 3. Esc closes the chooser.
key("KEYCODE_ESCAPE")
time.sleep(1)
ok("ChooserActivity" not in resumed(), f"Esc closes the chooser ({resumed()})")

# 4. Shared text -> link extracted.
sh(f"am start -W -a android.intent.action.SEND -t text/plain --es android.intent.extra.TEXT \"'Look: https://example.org/shared, nice'\" -n {CHOOSER}")
time.sleep(2)
ok("https://example.org/shared" in [n.get("text") for n in nodes(ui())], "shared text: link extracted")

# 5. Tap a tile: the link opens in that app, the chooser closes.
if tiles:
    b = re.findall(r"\d+", tiles[0]["bounds"])
    target_pkg = browsers.strip().splitlines()[0].split("/")[0] if browsers.strip() else ""
    sh(f"input tap {(int(b[0]) + int(b[2])) // 2} {(int(b[1]) + int(b[3])) // 2}")
    time.sleep(3)
    top = resumed()
    ok("ChooserActivity" not in top and top != "", f"tapping a tile opens the app ({top})")
    key("KEYCODE_HOME")

# 6. Welcome: not default -> button; default -> message and chooser opens with empty location.
sh(f"am force-stop {PKG}")
sh(f"am start -W -n {MAIN}")
time.sleep(2)
xml = ui()
texts = [n.get("text", "").upper() for n in nodes(xml)]
ok("SET JUNCTION RUST AS DEFAULT BROWSER" in texts and "JUNCTION RUST IS DEFAULT FOR OPENING LINKS" not in texts,
   "welcome (not default): button, no message")
ok("JUNCTION RUST" in texts and f"VERSION {VERSION}" in texts, "welcome shows name and version from Rust")
out = sh(f"cmd role add-role-holder android.app.role.BROWSER {PKG} 0; cmd role get-role-holders android.app.role.BROWSER")
ok(PKG in out, f"made default browser ({out.strip()})")
sh(f"am force-stop {PKG}")
sh(f"am start -W -n {MAIN}")
time.sleep(3)
xml = ui()
ok("re.sonny.junction.ChooserActivity" in resumed(), f"default: starts with the chooser ({resumed()})")
loc = [n for n in nodes(xml) if n.get("class") == "android.widget.EditText"]
ok(bool(loc) and loc[0].get("text") in ("", "Link"), f"default: empty location ({loc[0].get('text') if loc else None})")
key("KEYCODE_ESCAPE")
time.sleep(1)
texts = [n.get("text", "").upper() for n in nodes(ui())]
ok("JUNCTION RUST IS DEFAULT FOR OPENING LINKS" in texts and "SET JUNCTION RUST AS DEFAULT BROWSER" not in texts,
   "welcome (default): message instead of the button")

# 7. As the default browser, an implicit https intent reaches the chooser.
sh("am start -W -a android.intent.action.VIEW -c android.intent.category.BROWSABLE -d https://example.org/implicit")
time.sleep(2)
ok("ChooserActivity" in resumed() and "https://example.org/implicit" in [n.get("text") for n in nodes(ui())],
   "default browser: implicit link opens the chooser")

crash = subprocess.run(["adb", "logcat", "-d", "-b", "crash"], capture_output=True, text=True).stdout
ok(PKG not in crash, "no crash in logcat")
if PKG in crash:
    print(crash[-3000:])
print(f"\n{len(fails)} failure(s)")
sys.exit(1 if fails else 0)
