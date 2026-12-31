#!/usr/bin/env python3
"""Hosted CI smoke/regression test for the *built* Finanses frontend.

Uses isolated headless Chrome with a synthetic Tauri backend and loopback HTTP.
Never loads a real app profile, native API, the user's browser, or cloud data.
Requires Python 3 and a Chrome/Chromium executable on PATH. Set
FINANSES_TEST_CHROME to an explicit executable if needed. Run after npm run build.
"""
from __future__ import annotations

import argparse
import functools
import html
import http.server
import json
import os
from pathlib import Path
from urllib.parse import urlsplit
import re
import shutil
import subprocess
import sys
import tempfile
import threading

MOCK = r'''<script>
  const qaCalls = [];
  window.__FINANSES_QA_CALLS__ = qaCalls;
  const emptyPlan = () => ({
    incomes: {tAdv:0,tSal:0,lAdv:0,lSal:0,extraAdv:0,extraSal:0},
    fixed: {comm:0,rent:0}, creditCard: {amount:0,phase:'salary',isPaid:false,paidDate:''},
    distPct: {groc:55,wants:20,unplan:10,save:15}, goals:[],groceries:[],wants:[],unplanned:[],
    memos:'',groceryTags:[],wantsTags:[]
  });
  window.__TAURI_INTERNALS__ = {invoke: async (cmd) => {
    qaCalls.push(cmd);
    switch (cmd) {
      case 'profile_status': return {exists:true,user:{id:1,username:'owner',name:'QA'}};
      case 'read_plan': return emptyPlan();
      case 'read_stats': return [];
      case 'sync_settings': return {config:null,role:'owner',pending:0,conflicts:0};
      case 'check_update': return null;
      default: throw new Error('Unexpected mocked native command: '+cmd);
    }
  }};
</script>'''


def chrome_path() -> str:
    explicit = os.environ.get("FINANSES_TEST_CHROME")
    if explicit:
        resolved = shutil.which(explicit) or (explicit if Path(explicit).is_file() else None)
        if resolved:
            return resolved
        raise RuntimeError("FINANSES_TEST_CHROME does not identify an executable")
    for name in ("google-chrome", "google-chrome-stable", "chromium", "chromium-browser", "chrome"):
        resolved = shutil.which(name)
        if resolved:
            return resolved
    raise RuntimeError("No Chrome/Chromium on PATH. Use the hosted runner's Chrome or FINANSES_TEST_CHROME.")


def run_mode(chrome: str, url: str, profile: Path, reduced: bool) -> dict:
    args = [chrome, "--headless", "--disable-gpu", "--no-first-run", "--disable-default-apps",
            "--disable-sync", "--disable-background-networking", f"--user-data-dir={profile}",
            "--virtual-time-budget=20000", "--dump-dom"]
    if reduced:
        args.append("--force-prefers-reduced-motion=reduce")
    args.append(url)
    process = subprocess.run(args, capture_output=True, timeout=100, check=False)
    if process.returncode:
        raise RuntimeError(f"Headless Chrome exited {process.returncode}: {process.stderr.decode(errors='replace')[-1500:]}")
    raw = process.stdout.decode("utf-8", errors="replace")
    match = re.search(r'<pre id="result">(.*?)</pre>', raw, re.S)
    if not match or match.group(1) == "pending":
        raise RuntimeError("UI fixture timed out or did not return machine-readable results")
    result = json.loads(html.unescape(match.group(1)))
    if not isinstance(result, dict) or result.get("reduced") is not reduced:
        raise RuntimeError(f"Invalid fixture result or reduced-motion flag not applied: {result}")
    return result


def capture_phases(chrome: str, url: str, root: Path, capture_dir: Path) -> None:
    """Representative stills from the actual mounted DOM; not a simulated video."""
    capture_dir = capture_dir.resolve()
    capture_dir.mkdir(parents=True, exist_ok=True)
    for i, phase in enumerate(("start", "drag45", "drag120", "completed")):
        name = f"{i:02d}-{phase}"
        image = capture_dir / f"{name}.png"
        args = [chrome, "--headless", "--disable-gpu", "--no-first-run", "--disable-default-apps",
                "--disable-sync", "--disable-background-networking", f"--user-data-dir={root / name}",
                "--window-size=420,850", "--virtual-time-budget=7000", f"--screenshot={image}",
                f"{url}?phase={phase}"]
        process = subprocess.run(args, capture_output=True, timeout=100, check=False)
        if process.returncode or not image.is_file() or image.stat().st_size < 4096:
            raise RuntimeError(f"Visual capture failed: {phase}; {process.stderr.decode(errors='replace')[-1000:]}")
        print(f"[CAPTURE] {image.name}: {image.stat().st_size} bytes", flush=True)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dist", default="dist", type=Path)
    parser.add_argument("--capture-dir", type=Path, help="capture four representative actual DOM swipe phases after passing tests")
    opts = parser.parse_args()
    root = opts.dist.resolve()
    source = (root / "index.html").read_text(encoding="utf-8")
    if "</head>" not in source:
        raise RuntimeError("Missing built frontend document head")
    # The mock runs before the app bundle, and only in the synthetic page.
    page = source.replace("</head>", MOCK + "</head>").encode("utf-8")
    fixture = Path(__file__).with_name("ui-responsive.html").read_bytes()

    class Handler(http.server.SimpleHTTPRequestHandler):
        def __init__(self, *args, **kwargs):
            super().__init__(*args, directory=str(root), **kwargs)

        def do_GET(self):
            path = urlsplit(self.path).path
            if path not in ("/fixture", "/app"):
                return super().do_GET()
            payload = fixture if path == "/fixture" else page
            self.send_response(200)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.send_header("Content-Length", str(len(payload)))
            self.send_header("Cache-Control", "no-store")
            self.end_headers()
            self.wfile.write(payload)

        def log_message(self, *_):
            pass

    failures = []
    counts = []
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server, tempfile.TemporaryDirectory(prefix="finanses-ui-ci-") as temp:
        worker = threading.Thread(target=server.serve_forever)
        worker.start()
        try:
            for reduced in (False, True):
                result = run_mode(chrome_path(), f"http://127.0.0.1:{server.server_address[1]}/fixture",
                                  Path(temp) / ("reduced" if reduced else "normal"), reduced)
                label = "reduced motion" if reduced else "normal motion"
                checks = result.get("checks")
                if not isinstance(checks, list) or not checks:
                    raise RuntimeError(f"Empty fixture report for {label}: {result}")
                counts.append((label, len(checks)))
                for check in checks:
                    status = "PASS" if check.get("pass") is True else "FAIL"
                    print(f"[{status}] {label}: {check.get('name')} {check.get('detail', '')}", flush=True)
                    if status == "FAIL":
                        failures.append((label, check))
            if not failures and opts.capture_dir:
                capture_phases(chrome_path(), f"http://127.0.0.1:{server.server_address[1]}/fixture", Path(temp), opts.capture_dir)
        finally:
            server.shutdown()
            worker.join()
    for label, count in counts:
        print(f"{label}: {count} checks")
    if failures:
        print(f"{len(failures)} UI regression(s) detected", file=sys.stderr)
        return 1
    print("Finanses responsive UI smoke/regressions passed.")
    return 0


if __name__ == "__main__":
    sys.exit(main())