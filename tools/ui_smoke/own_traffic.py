"""WebView2 opens no connection for itself (session v0.6.1-H).

From the second launch on a same profile, WebView2 loaded its sign-in to
the Microsoft account and connected to Microsoft about three seconds after
the start, without any action. The network log of the browser does not show
it: this script reads the connections of the processes in the tables of
Windows (`connections.py`, which says what it cannot see).

What runs for real: the application, launched six times on one new profile
with a made-up PDF; the last launch is watched for a minute and a half.

Checks:
- the watch sees a connection of 50 ms made by a grandchild of this script;
- each launch shows its page (WebView2 has a process of the page), and the
  watch follows WebView2;
- no process of the application connects outside the machine.

For a control, give the script the build of the session v0.6.1-G: every
launch but the first must fail (all of them with v0.6.0, or when one of the
two features that matter is not cut). It needs Internet and, as far as is known, a
Microsoft account in the Windows session: without them, an old build may
pass too. The names of the features cut are not documented by Microsoft:
run this again when WebView2 changes version.

Needs a development or release build that embeds the current interface:

    python tools/build_ui.py
    cargo build -p fyp-app
    python tools/ui_smoke/own_traffic.py [path/to/fyp-app.exe]

The profile is a new folder under target/ui_smoke/, never the one of the
user. Windows only; about three minutes. Exit status 1 when a
check fails.
"""

import os
import shutil
import subprocess
import sys
import time

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import hidden_desktop  # noqa: E402
import merge_pages as base  # noqa: E402
from connections import Watch, processes, sees_a_short_connection  # noqa: E402

check = base.check
W = os.path.join(base.ROOT, "target", "ui_smoke", "own_traffic", str(os.getpid()))
LAUNCHES = 6
SHORT, LONG = 12, 90  # v0.6.0 made a request of Edge after 60 seconds


def page_processes(root):
    """How many processes of the page WebView2 runs for the process `root`."""
    query = (
        "$all = Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\"; "
        f"$browser = ($all | Where-Object ParentProcessId -eq {root}).ProcessId; "
        "@($all | Where-Object { $_.ParentProcessId -in $browser -and $_.CommandLine -match '--type=renderer' }).Count"
    )
    r = subprocess.run(["powershell", "-NoProfile", "-Command", query], capture_output=True, text=True)
    return int(r.stdout.strip() or 0)


def end(proc, watch):
    """Stop the application and wait for its WebView2 to end: the next launch
    takes the same profile."""
    tree = set(watch.tree)
    proc.kill()
    proc.wait(20)
    limit = time.time() + 20
    while time.time() < limit and any(pid in tree and name == "msedgewebview2.exe" for pid, (_, name) in processes().items()):
        time.sleep(0.2)


def main():
    check("the watch sees a connection of 50 ms", sees_a_short_connection())
    os.makedirs(W)
    pdf = base.labelled(os.path.join(W, "made-up.pdf"), "Page ", 2)
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith("WEBVIEW2_")}
    env["WEBVIEW2_USER_DATA_FOLDER"] = os.path.join(W, "profile")
    for launch in range(1, LAUNCHES + 1):
        seconds = LONG if launch == LAUNCHES else SHORT
        proc = hidden_desktop.start([base.EXE, pdf], env=env, cwd=W)
        watch = Watch(proc.pid)
        try:
            time.sleep(seconds)
            shown = page_processes(proc.pid) > 0 and watch.follows_webview()
            watch.stop()
            check(f"launch {launch}: the page is shown and watched", shown and proc.poll() is None)
            check(f"launch {launch}: no connection in {seconds} s", not watch.outside(), str(watch.outside()))
        finally:
            watch.stop()
            end(proc, watch)
    shutil.rmtree(W, ignore_errors=True)
    failed = [name for name, ok in base.RESULTS if not ok]
    print(f"{len(base.RESULTS) - len(failed)}/{len(base.RESULTS)} checks pass")
    print("without Internet or a Microsoft account in Windows, a faulty build passes too")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
