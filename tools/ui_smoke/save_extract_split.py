#!/usr/bin/env python3
"""Smoke test of the window, driven through the DevTools port of WebView2
(CDP): how saving, extracting and cutting write files (session v0.5.1-C2).
Written by the tester of that session, kept so that the checks can be run
again.

What runs for real: the interface's bridge to the Rust commands
(`save_document`, `split_document`, `pick_merge_files` once through the
native picker) and the files written. The other pickers are not driven:
the commands are called with the paths a picker would give, after Windows
asked before replacing. Checked: a document opened by a relative path stays
protected after a picker ran; `Enregistrer sous…` replaces a read-only file,
which stays read-only, with no temporary left; an extraction or a cut never
replaces the file last saved, however its path is spelt; a target held open
by another program is left intact and said so; a failed save is not
remembered as the file last saved.

Needs a development build that embeds the current interface:

    python tools/build_ui.py
    cargo build -p fyp-app
    python tools/ui_smoke/save_extract_split.py

No other 4YouPDF may run: instances share the WebView2 profile. Windows
only. Exit status 1 when a check fails.
"""

import json
import os
import shutil
import subprocess
import sys
import time

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import merge_pages as base  # noqa: E402

ROOT = base.ROOT
check = base.check
W = os.path.join(ROOT, "target", "ui_smoke", "save_extract_split")
X = os.path.join(W, "autre")


def writable_tree(folder):
    """Clear the read-only attribute of every file under `folder`."""
    for dirpath, _, files in os.walk(folder):
        for name in files:
            os.chmod(os.path.join(dirpath, name), 0o666)


def call(page, command, args):
    a = json.dumps(args)
    return page.js(
        f"window.__TAURI__.core.invoke({json.dumps(command)}, {a})"
        ".then(r => ({ok: r}), e => ({err: (e && e.message) || JSON.stringify(e)}))",
        wait=True,
    )


def save(page, path, order, extract):
    return call(page, "save_document", {"path": path, "order": order, "extract": extract})


def temporaries(folder):
    return [n for n in sorted(os.listdir(folder)) if n.endswith(".fyp-tmp")]


def main():
    if os.path.exists(W):
        writable_tree(W)
        shutil.rmtree(W)
    os.makedirs(X)
    doc = os.path.join(W, "doc.pdf")
    shutil.copy(os.path.join(base.FIXTURES, "mixed12.pdf"), doc)
    shutil.copy(os.path.join(base.FIXTURES, "minimal.pdf"), os.path.join(X, "other.pdf"))
    shutil.copy(os.path.join(base.FIXTURES, "minimal.pdf"), os.path.join(X, "doc.pdf"))

    relative = os.path.relpath(doc, ROOT)
    proc, page = base.launch(relative)
    try:
        end = time.time() + 30
        r = None
        while time.time() < end:
            r = save(page, os.path.join(W, "first.pdf"), [0], True)
            if "ok" in r:
                break
            time.sleep(0.3)
        check("a document opened by a relative path: an extraction goes through", "ok" in r, json.dumps(r))

        # The native merge picker runs, as it may change the current folder
        # (`window.__native` lets it through the stub of merge_pages.py).
        page.js(
            "window.__native = true; window.__mf = null; window.__TAURI__.core.invoke('pick_merge_files')"
            ".then(r => window.__mf = {ok: r}, e => window.__mf = {err: String(e)}); 1"
        )
        dialog = base.picker(proc.pid, "Fusionner à la suite du document")
        check("the merge picker opens", dialog is not None)
        if dialog:
            base.choose(dialog, os.path.join(X, "other.pdf"))
        end = time.time() + 20
        while time.time() < end and page.js("window.__mf") is None:
            time.sleep(0.2)
        picked = page.js("window.__mf")
        check("the picker gives the file back", bool(picked and picked.get("ok")), json.dumps(picked))
        before = base.digest(doc)
        r = save(page, doc, [0], True)
        check(
            "after the picker, extracting over the file open is refused",
            "err" in r and "document ouvert" in r["err"],
            json.dumps(r, ensure_ascii=False),
        )
        r = save(page, relative, [0], True)
        check("by the relative path it was opened by too", "err" in r, json.dumps(r, ensure_ascii=False))
        check("the file open keeps its bytes", base.digest(doc) == before)
        other_doc = base.digest(os.path.join(X, "doc.pdf"))

        # Save as over a read-only B.pdf, as confirmed in the Windows dialog.
        b = os.path.join(W, "B.pdf")
        shutil.copy(os.path.join(base.FIXTURES, "minimal.pdf"), b)
        os.chmod(b, 0o444)
        r = save(page, b, list(range(12)), False)
        check(
            "save as over a read-only B.pdf replaces it",
            "ok" in r and r["ok"]["pages"] == 12,
            json.dumps(r, ensure_ascii=False),
        )
        check("B.pdf stays read-only", not os.access(b, os.W_OK))
        check("no temporary left", not temporaries(W), json.dumps(temporaries(W)))
        b_digest = base.digest(b)
        for target in [b, os.path.join(W, "b.PDF"), os.path.join(X, "..", "B.pdf"), os.path.join(W, ".", "B.pdf")]:
            r = save(page, target, [0], True)
            check(
                f"extracting to {os.path.relpath(target, W)} is refused: the file last saved",
                "err" in r and "tout juste enregistré" in r["err"],
                json.dumps(r, ensure_ascii=False),
            )
        check("B.pdf keeps its bytes", base.digest(b) == b_digest)

        # A cut whose first part would be the file last saved.
        part = os.path.join(W, "doc_partie-01.pdf")
        save(page, part, [0], False)
        r = call(page, "split_document", {"parts": [[0], [1]], "dir": W})
        check(
            "a cut whose first part is the file last saved is refused",
            "err" in r and "tout juste enregistré" in r["err"],
            json.dumps(r, ensure_ascii=False),
        )
        r = call(page, "split_document", {"parts": [[0], [1]], "dir": X + "\\..\\"})
        check("through a roundabout folder too", "err" in r, json.dumps(r, ensure_ascii=False))
        save(page, b, list(range(12)), False)
        os.chmod(part, 0o666)
        os.remove(part)
        r = call(page, "split_document", {"parts": [[0], [1, 2]], "dir": W})
        check("a cut writes two parts", "ok" in r and len(r["ok"]["files"]) == 2, json.dumps(r, ensure_ascii=False))
        check("no temporary left", not temporaries(W), json.dumps(temporaries(W)))

        # A target another program holds open without sharing.
        c = os.path.join(W, "C.pdf")
        shutil.copy(os.path.join(base.FIXTURES, "minimal.pdf"), c)
        c_digest = base.digest(c)
        holder = subprocess.Popen(
            [
                "powershell",
                "-NoProfile",
                "-Command",
                f"$s=[System.IO.File]::Open('{c}','Open','Read','None'); 'held'; Start-Sleep 20; $s.Close()",
            ],
            stdout=subprocess.PIPE,
            text=True,
        )
        holder.stdout.readline()
        r = save(page, c, [0], False)
        check(
            "save as over a file held open fails and says it is intact",
            "err" in r and "n'a pas été modifié" in r["err"],
            json.dumps(r, ensure_ascii=False),
        )
        r = save(page, c, [0], True)
        check(
            "extracting over it fails the same way",
            "err" in r and "n'a pas été modifié" in r["err"],
            json.dumps(r, ensure_ascii=False),
        )
        holder.kill()
        holder.wait()
        check("C.pdf keeps its bytes, no temporary", base.digest(c) == c_digest and not temporaries(W))
        check("a failed save is not remembered: B.pdf is still protected", "err" in save(page, b, [0], True))

        # Save as over the file open itself, then elsewhere.
        r = save(page, doc, list(range(12)), False)
        check("save as over the file open is allowed", "ok" in r, json.dumps(r, ensure_ascii=False))
        r = save(page, b, [0], True)
        check("B.pdf is free once another file is saved", "ok" in r, json.dumps(r, ensure_ascii=False))
        check("the doc.pdf of the other folder is untouched", base.digest(os.path.join(X, "doc.pdf")) == other_doc)
    finally:
        base.stop(proc)
        writable_tree(W)
    passed = sum(1 for _, ok in base.RESULTS if ok)
    print(f"\n{passed}/{len(base.RESULTS)} checks passed")
    return 0 if passed == len(base.RESULTS) else 1


if __name__ == "__main__":
    sys.exit(main())
