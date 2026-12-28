#!/usr/bin/env python3
"""Smoke test of the window, driven through the DevTools port of WebView2
(CDP): a signed document is announced (session v0.6.1-G, second part).

What runs for real: the window, the search for a signature in
`tests/fixtures/signed.pdf`, and the files written. What is stubbed: the
native pickers, as in `merge_pages.py` and `extract_split.py`.

Checks:
- a banner says the document is signed, as soon as it opens;
- a reminder follows a save, an extraction and a cut;
- the document open keeps its bytes;
- a signed file merged into another is announced, in a notice;
- an empty signature field gives no banner, and no reminder;
- no text says a signature is valid.

Needs a development build that embeds the current interface:

    python tools/build_ui.py
    cargo build -p fyp-app
    python tools/ui_smoke/signed.py

No other 4YouPDF may run: instances share the WebView2 profile. Windows
only. Exit status 1 when a check fails.
"""

import json
import os
import re
import shutil
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import extract_split  # noqa: E402
import merge_pages as base  # noqa: E402

check = base.check
W = os.path.join(base.ROOT, "target", "ui_smoke", "signed")
BANNER = (
    "Ce document est signé électroniquement. L'enregistrer avec 4YouPDF rendra sa signature invalide : gardez l'original."
)
END = " par la signature électronique du document d'origine : gardez l'original."
SAVED = "Le fichier enregistré n'est pas couvert" + END
EXTRACTED = "Le fichier extrait n'est pas couvert" + END
CUT = "Les fichiers découpés ne sont pas couverts" + END
SEEN = []


def said(s):
    """The texts of the notices on screen, about a signature."""
    texts = [text for _, text in s["notices"] if re.search("sign(é|ature) électronique", text)]
    SEEN.extend(texts)
    return texts


def write_everything(page, folder):
    """Save, extract page 1, then cut page by page; what was said of a
    signature after the three."""
    parts = os.path.join(folder, "parts")
    os.makedirs(parts)
    page.js(f"window.__dir = {json.dumps(parts)}")
    page.js(f"window.__saveTo = {json.dumps(os.path.join(folder, 'saved.pdf'))}")
    page.ctrl("s")
    base.wait(page, "the file saved", lambda s: s["status"].startswith("Enregistré :"))
    page.js(f"window.__saveTo = {json.dumps(os.path.join(folder, 'page.pdf'))}")
    page.click('#grid .tile[data-position="0"]')
    page.ctrl("e")
    base.wait(page, "the page extracted", lambda s: s["status"].startswith("Extrait :"))
    page.ctrl("d")
    base.wait(page, "the banner of the cut", lambda s: s["split"])
    page.type_in("#notices form.split .split-every", "1")
    page.click("#notices form.split button.primary")
    s = base.wait(page, "the cut done", lambda s: not s["split"] and any("2 fichiers écrits" in n[1] for n in s["notices"]))
    check("the four files are written", len(os.listdir(parts)) == 2 and len(os.listdir(folder)) == 3, str(os.listdir(folder)))
    return said(s)


def session(name):
    folder = os.path.join(W, name)
    os.makedirs(folder)
    doc = os.path.join(W, f"{name}.pdf")
    shutil.copy(os.path.join(base.FIXTURES, f"{name}.pdf"), doc)
    proc, page = base.launch(doc)
    page.js(extract_split.FOLDER)
    return folder, doc, proc, page


def main():
    shutil.rmtree(W, ignore_errors=True)
    os.makedirs(W)

    folder, doc, proc, page = session("signed")
    try:
        s = base.wait(page, "signed.pdf open", lambda s: s["tiles"] == [0, 1], timeout=40)
        check("a signed document: the banner, once, as a warning", s["notices"] == [["warn", BANNER]], json.dumps(s["notices"], ensure_ascii=False))
        said(s)
        before = base.digest(doc)
        texts = write_everything(page, folder)
        check("a reminder after the save, the extraction and the cut", texts == [BANNER, SAVED, EXTRACTED, CUT], json.dumps(texts, ensure_ascii=False))
        check("the signed document keeps its bytes", base.digest(doc) == before)
    finally:
        base.stop(proc)

    folder, _, proc, page = session("signature-empty")
    try:
        s = base.wait(page, "signature-empty.pdf open", lambda s: s["tiles"] == [0, 1], timeout=40)
        check("an empty signature field: no banner", s["notices"] == [], json.dumps(s["notices"], ensure_ascii=False))
        texts = write_everything(page, folder)
        check("and no reminder", texts == [], json.dumps(texts, ensure_ascii=False))
        base.ask_merge(page, [base.candidate(doc, 2)])
        page.enter()
        s = base.wait(page, "the merge done", lambda s: s["merge"] is None and len(s["tiles"]) == 4)
        texts = said(s)
        expected = "« signed.pdf » est signé électroniquement. Sa signature ne couvrira pas le document fusionné : gardez l'original."
        check("a signed file merged is announced", texts == [expected], json.dumps(texts, ensure_ascii=False))
    finally:
        base.stop(proc)

    check("no text says a signature is valid", SEEN and not any(re.search(r"\b(valide|valable|authentique)", t) for t in SEEN))
    failed = [name for name, ok in base.RESULTS if not ok]
    print(f"\n{len(base.RESULTS) - len(failed)}/{len(base.RESULTS)} checks passed")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
