#!/usr/bin/env python3
"""Smoke test of the window, driven through the DevTools port of WebView2
(CDP): extracting the selection and cutting the document, as the user does
them (palier v0.5.1, closing session). Where save_extract_split.py checks
how the files are written, this one checks what the interface asks and
what ends up in the files: the pages selected, in order; the banner of the
cut, its preview, its refusals, and the parts it writes, a page turned
included. Not yet checked here: an extraction or a cut after pages were
moved or deleted (docs/backlog-technique.md).

What runs for real: the interface, the keyboard and the mouse (synthetic
input), the Rust commands `save_document` and `split_document`, the files
written. What is stubbed: the two native pickers, `pick_save_file` and
`pick_folder`, answered by a wrapper of `window.__TAURI__.core.invoke`
with the path this script chose (a native picker is driven once, in
merge_pages.py).

Needs a development build that embeds the current interface:

    python tools/build_ui.py
    cargo build -p fyp-app
    python tools/ui_smoke/extract_split.py [path/to/fyp-app.exe]

No other 4YouPDF may run: instances share the WebView2 profile. Windows
only. Exit status 1 when a check fails.
"""

import json
import os
import shutil
import sys
import time

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import merge_pages as base  # noqa: E402

check = base.check
W = os.path.join(base.ROOT, "target", "ui_smoke", "extract_split")

# The folder picker, stubbed like the save picker of merge_pages.WRAP.
FOLDER = r"""
(() => {
  const inner = window.__TAURI__.core.invoke;
  window.__dir = null;
  window.__TAURI__ = {
    ...window.__TAURI__,
    core: {
      ...window.__TAURI__.core,
      invoke: (command, args) => command === "pick_folder"
        ? (window.__calls.push([command, null]), Promise.resolve(window.__dir))
        : inner(command, args),
    },
  };
  return true;
})()
"""

SPLIT = r"""
(() => {
  const form = document.querySelector("#notices form.split");
  if (form === null) return null;
  const before = form.querySelector('input[value="before"]');
  const error = form.querySelector(".split-error");
  return {
    named: form.closest(".notice").querySelector("span").textContent,
    note: form.querySelector(".split-note").textContent,
    error: error.hidden ? "" : error.textContent,
    every: form.querySelector('input[value="every"]').checked,
    beforeDisabled: before.disabled,
    beforeChecked: before.checked,
    cuts: before.closest("label").querySelector(".split-cuts").textContent,
    field: form.querySelector(".split-every").value,
  };
})()
"""


def split(page):
    """The banner of the cut as it stands, every field empty when it is
    not on screen, so that a check fails rather than the script."""
    return page.js(SPLIT) or {
        "named": "", "note": "", "error": "", "every": False, "beforeDisabled": False,
        "beforeChecked": False, "cuts": "", "field": "", "absent": True,
    }


def ctrl_click(page, selector):
    """Click `selector` with Ctrl held: adds a tile to the selection."""
    rect = page.js(
        f"(() => {{ const e = document.querySelector({json.dumps(selector)}); e.scrollIntoView({{block: 'nearest'}}); "
        "const r = e.getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; })()"
    )
    x, y = rect[0] + rect[2] / 2, rect[1] + rect[3] / 2
    page.call("Input.dispatchMouseEvent", type="mouseMoved", x=x, y=y, modifiers=2)
    page.call("Input.dispatchMouseEvent", type="mousePressed", x=x, y=y, button="left", clickCount=1, modifiers=2)
    page.call("Input.dispatchMouseEvent", type="mouseReleased", x=x, y=y, button="left", clickCount=1, modifiers=2)


def calls(page, command):
    return [c for c in base.state(page)["calls"] if c == command]


def wait_file(path, timeout=20.0):
    end = time.time() + timeout
    while time.time() < end:
        if os.path.exists(path):
            return True
        time.sleep(0.1)
    return False


def labels(path):
    return [label for label, _ in base.read_pages(path)]


def main():
    if os.path.exists(W):
        shutil.rmtree(W)
    os.makedirs(W)
    doc = base.labelled(os.path.join(W, "doc.pdf"), "P", 6)
    before = base.digest(doc)
    proc, page = base.launch(doc)
    try:
        page.js(FOLDER)
        s = base.wait(page, "doc.pdf open", lambda s: s["tiles"] == [0, 1, 2, 3, 4, 5], timeout=40)
        check("doc.pdf open, six pages, not modified", not s["modified"])

        # -- Extraction ------------------------------------------------------
        page.ctrl("e")
        time.sleep(0.5)
        check("Ctrl+E without a selection asks for no file", calls(page, "pick_save_file") == [])

        page.click('#grid .tile[data-position="1"]')
        ctrl_click(page, '#grid .tile[data-position="3"]')
        ctrl_click(page, '#grid .tile[data-position="4"]')
        s = base.state(page)
        check("Ctrl+click adds tiles to the selection", sorted(s["selected"]) == [1, 3, 4], json.dumps(s["selected"]))
        out = os.path.join(W, "selection.pdf")
        page.js(f"window.__saveTo = {json.dumps(out)}")
        page.ctrl("e")
        s = base.wait(page, "the extraction written", lambda s: s["status"].startswith("Extrait :"))
        check("Ctrl+E asks for a file and writes it", wait_file(out), s["status"])
        check("the file holds the pages selected, in order", labels(out) == ["P2", "P4", "P5"], str(labels(out)))
        check("the status gives the page count", "3 pages" in s["status"], s["status"])
        name = page.js("window.__calls.filter(c => c[0] === 'pick_save_file').map(c => c[1])")
        check(
            "the picker proposes « doc-extrait.pdf »",
            bool(name) and "doc-extrait.pdf" in json.dumps(name[-1]),
            json.dumps(name, ensure_ascii=False),
        )
        check("the document is not marked modified", not s["modified"])
        check("doc.pdf keeps its bytes", base.digest(doc) == before)

        out2 = os.path.join(W, "menu.pdf")
        page.js(f"window.__saveTo = {json.dumps(out2)}")
        # A right-click alone selects the tile it is on: a left click
        # first could start a drag that the menu's click would drop.
        page.click('#grid .tile[data-position="5"]', button="right")
        page.click('#context-menu button[data-action="extract"]')
        base.wait(page, "the extraction from the menu", lambda s: os.path.exists(out2) and s["status"].startswith("Extrait :"))
        check("the context menu extracts the tile right-clicked", labels(out2) == ["P6"], str(labels(out2)))

        page.js("window.__saveTo = null")
        page.ctrl("e")
        time.sleep(0.5)
        check("a picker closed without a file writes nothing", sorted(os.listdir(W)) == ["doc.pdf", "menu.pdf", "selection.pdf"])

        # -- The banner of the cut --------------------------------------------
        page.key(27, "Escape", "Escape")
        page.click('#grid .tile[data-position="0"]')
        page.ctrl("d")
        sp = split(page)
        end = time.time() + 10
        while time.time() < end and sp.get("absent"):
            time.sleep(0.1)
            sp = split(page)
        check("Ctrl+D opens the banner of the cut, naming the document", not sp.get("absent") and "doc.pdf" in sp["named"], json.dumps(sp, ensure_ascii=False))
        check("by default, every 10 pages", not sp.get("absent") and sp["every"] and sp["field"] == "10")
        # Ten pages per file on a document of six: no preview, and the
        # refusal comes only once asked (docs/backlog-ui.md).
        check("10 on six pages: no preview", not sp.get("absent") and sp["note"] == "", sp and sp["note"])
        page.enter()
        time.sleep(0.5)
        sp = split(page)
        check(
            "asked, 10 is refused: the document has only six pages",
            not sp.get("absent") and "n'a que 6 pages" in sp["error"],
            json.dumps(sp, ensure_ascii=False),
        )
        check(
            "cutting before the first page alone is not offered",
            not sp.get("absent") and sp["beforeDisabled"] and sp["cuts"] == "",
            json.dumps(sp, ensure_ascii=False),
        )
        page.type_in("#notices form.split .split-every", "4")
        sp = split(page)
        check("every 4 pages: « 2 fichiers : 4 + 2 pages. »", sp["note"] == "2 fichiers : 4 + 2 pages.", sp["note"])
        page.type_in("#notices form.split .split-every", "0")
        page.enter()
        time.sleep(0.5)
        sp = split(page)
        check("0 is refused in the banner, which stays open", not sp.get("absent") and sp["error"] != "", json.dumps(sp, ensure_ascii=False))
        check("no folder is asked for after a refusal", calls(page, "pick_folder") == [])
        page.type_in("#notices form.split .split-every", "4")
        sp = split(page)
        check("the refusal goes once the field changes", sp["error"] == "", sp["error"])

        parts = os.path.join(W, "parts")
        os.makedirs(parts)
        page.js(f"window.__dir = {json.dumps(parts)}")
        page.click("#notices form.split button.primary")
        s = base.wait(page, "the cut done", lambda s: not s["split"] and any("2 fichiers écrits" in n[1] for n in s["notices"]))
        written = sorted(os.listdir(parts))
        check("the cut writes two parts", written == ["doc_partie-01.pdf", "doc_partie-02.pdf"], json.dumps(written))
        check(
            "each holds its pages",
            len(written) == 2
            and labels(os.path.join(parts, written[0])) == ["P1", "P2", "P3", "P4"]
            and labels(os.path.join(parts, written[1])) == ["P5", "P6"],
        )
        check("the banner closes, a notice names the files", not s["split"])
        check("the document is still not modified", not s["modified"])

        page.ctrl("d")
        base.wait(page, "the banner again", lambda s: s["split"])
        page.type_in("#notices form.split .split-every", "4")
        stamps = [os.path.getmtime(os.path.join(parts, n)) for n in written]
        page.click("#notices form.split button.primary")
        end = time.time() + 10
        sp = split(page)
        while time.time() < end and sp["error"] == "":
            time.sleep(0.1)
            sp = split(page)
        check(
            "the same cut again is refused in the banner: the names exist",
            not sp.get("absent") and "existent déjà" in sp["error"],
            json.dumps(sp, ensure_ascii=False),
        )
        check(
            "the parts are left as they were, and nothing else is written",
            sorted(os.listdir(parts)) == written
            and [os.path.getmtime(os.path.join(parts, n)) for n in written] == stamps,
            json.dumps(sorted(os.listdir(parts))),
        )
        page.key(27, "Escape", "Escape")
        check("Échap closes the banner", not base.state(page)["split"])

        # -- Cutting before the pages selected, with a page turned -----------
        page.click('#grid .tile[data-position="2"]')
        page.key(82, "KeyR", "r", text="r")
        base.wait(page, "page 3 turned", lambda s: "pivotée" in s["status"])
        ctrl_click(page, '#grid .tile[data-position="4"]')
        page.ctrl("d")
        base.wait(page, "the banner, cuts offered", lambda s: s["split"])
        sp = split(page)
        check("two pages selected: « (2 coupures) »", not sp["beforeDisabled"] and sp["cuts"] == " (2 coupures)", json.dumps(sp, ensure_ascii=False))
        page.click('#notices form.split input[value="before"]')
        sp = split(page)
        check("its preview: « 3 fichiers : 2 + 2 + 2 pages. »", sp["note"] == "3 fichiers : 2 + 2 + 2 pages.", sp["note"])
        before_dir = os.path.join(W, "before")
        os.makedirs(before_dir)
        page.js(f"window.__dir = {json.dumps(before_dir)}")
        page.click("#notices form.split button.primary")
        base.wait(page, "the cut before the pages", lambda s: not s["split"])
        got = [base.read_pages(os.path.join(before_dir, n)) for n in sorted(os.listdir(before_dir))]
        check(
            "three parts, cut before pages 3 and 5, page 3 turned",
            got == [[("P1", 0), ("P2", 0)], [("P3", 90), ("P4", 0)], [("P5", 0), ("P6", 0)]],
            str(got),
        )
        check("doc.pdf still keeps its bytes", base.digest(doc) == before)
    finally:
        base.stop(proc)
    passed = sum(1 for _, ok in base.RESULTS if ok)
    print(f"\n{passed}/{len(base.RESULTS)} checks passed")
    return 0 if passed == len(base.RESULTS) else 1


if __name__ == "__main__":
    sys.exit(main())
