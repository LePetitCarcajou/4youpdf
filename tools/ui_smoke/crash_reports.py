"""A crash of the window sends no report to Microsoft (session v0.6.1-G).

What runs for real: the application on a made-up PDF, and three crashes of
WebView2 asked through its debugging port: its GPU process, the page, the
browser. For each, WebView2 writes a dump of memory in its profile, and a
record that says how many times it tried to send it.

Checks:
- each crash leaves a dump and its record: without them, the script would
  see no attempt because there was no crash;
- each record is closed, not waiting to be sent later;
- no record has an attempt to send, nor an answer of the server;
- no process of the application opened a TCP connection outside the machine
  meanwhile (`connections.py`), whatever the records say, and WebView2 was
  among the processes watched.

It does not see a crash that Windows handles itself, without WebView2.

The profile is a new folder under target/ui_smoke/, never the one of the
user, and the application gets a bare environment: a dump holds the one of
its process, and a faulty build would send it. For a control, give the
script a build older than the switch (v0.6.0): the reports leave for
Microsoft, and the checks on the sending must fail.

The switch is not documented by Microsoft: run this again when WebView2
changes version. The form of the record is the one of Crashpad on Windows,
version 8; another one stops the script.

Needs a development build that embeds the current interface:

    python tools/build_ui.py
    cargo build -p fyp-app
    python tools/ui_smoke/crash_reports.py [path/to/fyp-app.exe]

Windows only. Exit status 1 when a check fails.
"""

import json
import os
import re
import shutil
import struct
import sys
import time
import urllib.request

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import hidden_desktop  # noqa: E402
import merge_pages as base  # noqa: E402
from connections import Watch  # noqa: E402

check = base.check
W = os.path.join(base.ROOT, "target", "ui_smoke", "crash_reports")
PROFILE = os.path.join(W, "profile")
CRASHPAD = os.path.join(PROFILE, "EBWebView", "Crashpad")
KEPT = ("SYSTEMROOT", "SYSTEMDRIVE", "WINDIR", "TEMP", "TMP", "LOCALAPPDATA", "APPDATA", "USERPROFILE", "PROGRAMDATA")
HEADER, RECORD = 16, 56


def records():
    """`(last attempt, attempts, state)` of each report, from the metadata of Crashpad:
    a header (magic, version, count, padding), then records of 56 bytes. In
    each, at byte 32: the time of the last attempt to send, the number of
    attempts, the state."""
    try:
        with open(os.path.join(CRASHPAD, "metadata"), "rb") as f:
            data = f.read()
    except OSError:
        return []
    if len(data) < HEADER:
        return []
    magic, version, count = struct.unpack_from("<4sII", data)
    if magic != b"CPAD"[::-1] or version != 8 or len(data) < HEADER + count * RECORD:
        raise RuntimeError(f"unknown form of the crash records: {magic} version {version}")
    return [struct.unpack_from("<qii", data, HEADER + i * RECORD + 32) for i in range(count)]


def dumps():
    folder = os.path.join(CRASHPAD, "reports")
    names = os.listdir(folder) if os.path.isdir(folder) else []
    return [n for n in names if n.endswith(".dmp") and os.path.getsize(os.path.join(folder, n)) > 0]


def answers():
    """Identifiers of 17 to 20 digits that the server gave the reports."""
    try:
        with open(os.path.join(CRASHPAD, "watson_metadata"), "rb") as f:
            return re.findall(rb"\0(\d{17,20})\0", f.read())
    except OSError:
        return []


def crash(socket, method, count):
    """Ask for a crash, then wait for the record that makes `count`, and
    the seconds in which a faulty build sends it (under two, measured)."""
    try:
        socket.send(json.dumps({"id": 100000 + count, "method": method}))
    except OSError:
        pass
    end = time.time() + 20
    while time.time() < end and (len(records()) < count or len(dumps()) < count):
        time.sleep(0.25)
    check(f"{method}: a dump and its record", len(records()) == count and len(dumps()) == count, f"{records()} {dumps()}")
    time.sleep(5)


def main():
    if base.port_open():
        sys.exit(f"port {base.PORT} is open: another 4YouPDF runs")
    shutil.rmtree(W, ignore_errors=True)
    os.makedirs(W)
    pdf = base.labelled(os.path.join(W, "made-up.pdf"), "Page ", 2)
    env = {k: v for k, v in os.environ.items() if k.upper() in KEPT}
    env["PATH"] = os.path.join(os.environ["SYSTEMROOT"], "System32")
    env["WEBVIEW2_USER_DATA_FOLDER"] = PROFILE
    env["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = f"--remote-debugging-port={base.PORT}"
    proc = hidden_desktop.start([base.EXE, pdf], env=env, cwd=W)
    watch = Watch(proc.pid)
    try:
        page = base.Page()
        time.sleep(3)
        with urllib.request.urlopen(f"http://127.0.0.1:{base.PORT}/json/version", timeout=5) as r:
            browser = base.WebSocket(json.load(r)["webSocketDebuggerUrl"])
        check("the watch follows WebView2", watch.follows_webview())
        crash(browser, "Browser.crashGpuProcess", 1)
        crash(page.ws, "Page.crash", 2)
        crash(browser, "Browser.crash", 3)
        found = records()
        check("each report is closed, not waiting", found and all(state == 2 for _, _, state in found), str(found))
        check("no attempt to send a report", found and all(last == 0 and n == 0 for last, n, _ in found), str(found))
        check("no answer of the server", not answers(), str(answers()))
        watch.stop()
        check("no connection outside the machine", not watch.outside(), str(watch.outside()))
    finally:
        watch.stop()
        base.stop(proc)
    failed = [name for name, ok in base.RESULTS if not ok]
    print(f"{len(base.RESULTS) - len(failed)}/{len(base.RESULTS)} checks pass")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
