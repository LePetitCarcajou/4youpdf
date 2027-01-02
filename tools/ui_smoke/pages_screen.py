#!/usr/bin/env python3
"""Smoke test of the look of the grid (rampe v0.7.0, session A), driven
through the DevTools port of WebView2 like merge_pages.py, whose client and
launcher this reuses.

Each check says what a user would notice:

- a double-click on a page that is not selected opens that page, and the grid
  does not move when a page is selected;
- each button of the toolbar and of the bar above the grid acts;
- a selected page is told without its colour: a tick, a thicker frame, a
  number in bold, and the bar says which pages;
- the tick and the × do not meet, and a page in landscape sits in a tile of
  the same size as its neighbours;
- what has the keyboard shows the ring of the sheet, 3:1 at least against its
  ground, in the order of the screen;
- a long document, a long name, several banners at once and the scales of
  Windows change nothing to that;
- at 1100 x 760 and at 640 x 400, with and without the bookmarks, no text is
  cut, nothing overlaps, nothing leaves the window, and each button keeps its
  name.

The native pickers are answered by the script. Screenshots go to
target/ui_smoke/visuel/.

    python tools/build_ui.py
    cargo build -p fyp-app
    python tools/ui_smoke/pages_screen.py [path/to/fyp-app.exe]

Windows only. Exit status 1 when a check fails.
"""

import base64
import json
import os
import re
import shutil
import sys
import tempfile
import time

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import merge_pages as base  # noqa: E402  (the CDP client and the launcher)

check = base.check
SHOTS = os.path.join(base.ROOT, "target", "ui_smoke", "visuel")
MIXED = os.path.join(base.FIXTURES, "mixed12.pdf")
SIZES = [(1100, 760), (640, 400)]
BAR = ["rotate-left", "rotate-right", "extract", "delete"]
NAMES = {
    "open": "Ouvrir",
    "merge": "Fusionner",
    "split": "Découper",
    "undo": "Annuler",
    "redo": "Refaire",
    "save": "Enregistrer sous…",
    "rotate-left": "Pivoter à gauche",
    "rotate-right": "Pivoter à droite",
    "extract": "Extraire…",
    "delete": "Supprimer",
}

LOOK = r"""
(() => {
  const box = (e) => { const r = e.getBoundingClientRect(); return [r.left, r.top, r.width, r.height].map((v) => Math.round(v * 10) / 10); };
  const tiles = [...document.querySelectorAll("#grid .tile")];
  return {
    grid: box(document.getElementById("grid")),
    tiles: tiles.map((t) => ({
      box: box(t),
      page: box(t.querySelector(".page")),
      label: t.querySelector(".label").textContent,
      bold: Number(getComputedStyle(t.querySelector(".label")).fontWeight) >= 600,
      tick: t.querySelector(".tick").getClientRects().length > 0,
      frame: getComputedStyle(t).boxShadow !== "none",
    })),
    bar: {
      hidden: document.getElementById("selection-bar").getClientRects().length === 0,
      count: document.getElementById("selection-count").textContent,
      pages: document.getElementById("selection-pages").textContent,
    },
    disabled: Object.fromEntries([...document.querySelectorAll(".toolbar button, .selection-bar button")].map((b) => [b.id, b.disabled])),
    viewer: document.getElementById("viewer").hidden ? null : document.getElementById("viewer-number").value,
    status: document.getElementById("status-text").textContent,
  };
})()
"""

# What is wrong with the layout, in words: nothing when all is well. A text
# is cut when it is wider than its box; names folded on purpose are 1 px.
FAULTS = r"""
(() => {
  const faults = [];
  const shown = (e) => e.getClientRects().length > 0 && e.getBoundingClientRect().width > 1.5;
  const name = (e) => e.id ? `#${e.id}` : `${e.tagName.toLowerCase()}.${e.className}`;
  const W = innerWidth, H = innerHeight;
  const root = document.documentElement;
  if (root.scrollWidth > W || root.scrollHeight > H) faults.push("the page itself overflows");
  for (const e of document.querySelectorAll("button, span, .label, p, input")) {
    if (!shown(e) || e.closest("#viewer, .sprite") !== null) continue;
    if (e.matches("button, span, .label, p") && e.scrollWidth > e.clientWidth + 1 && e.clientWidth > 0 && getComputedStyle(e).display !== "inline") {
      faults.push(`${name(e)} cut: ${e.textContent.trim().slice(0, 40)}`);
    }
  }
  for (const bar of document.querySelectorAll(".toolbar, .selection-bar, .status, .notice")) {
    if (!shown(bar)) continue;
    const outer = bar.getBoundingClientRect();
    const kids = [...bar.children].filter(shown).filter((e) => !e.matches(".spacer"));
    kids.forEach((kid, i) => {
      const r = kid.getBoundingClientRect();
      if (r.left < outer.left - 0.5 || r.right > outer.right + 0.5 || r.top < outer.top - 0.5 || r.bottom > outer.bottom + 0.5 || r.right > W + 0.5) {
        faults.push(`${name(kid)} out of ${name(bar)}`);
      }
      for (const other of kids.slice(i + 1)) {
        const o = other.getBoundingClientRect();
        if (r.left < o.right - 0.5 && o.left < r.right - 0.5 && r.top < o.bottom - 0.5 && o.top < r.bottom - 0.5) {
          faults.push(`${name(kid)} over ${name(other)}`);
        }
      }
    });
  }
  for (const label of document.querySelectorAll("#grid .label")) {
    const text = document.createRange();
    text.selectNodeContents(label);
    const r = text.getBoundingClientRect(), card = label.closest(".tile").getBoundingClientRect();
    if (r.left < card.left || r.right > card.right) faults.push(`« ${label.textContent} » out of its tile`);
  }
  const grid = document.getElementById("grid-root").getBoundingClientRect();
  if (grid.height < 80) faults.push(`the grid is ${grid.height} px high`);
  return faults;
})()
"""

# The ring of what has the keyboard, and its contrast with what is behind.
RING = r"""
(() => {
  const e = document.activeElement;
  const s = getComputedStyle(e);
  const rgb = (c) => (c.match(/[\d.]+/g) ?? []).map(Number);
  const lum = (c) => { const [r, g, b] = c.map((v) => { v /= 255; return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; }); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
  let ground = e.parentElement;
  while (ground && (rgb(getComputedStyle(ground).backgroundColor)[3] ?? 1) === 0) ground = ground.parentElement;
  const a = lum(rgb(s.outlineColor).slice(0, 3)), b = lum(rgb(getComputedStyle(ground).backgroundColor).slice(0, 3));
  return {
    id: e.id || (e.classList.contains("tile") ? `tile ${e.dataset.position}` : e.className || e.tagName),
    style: s.outlineStyle, width: parseFloat(s.outlineWidth),
    contrast: (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05),
  };
})()
"""


def look(page):
    return page.js(LOOK)


def until(page, what, predicate, timeout=20.0):
    end = time.time() + timeout
    while time.time() < end:
        seen = look(page)
        if predicate(seen):
            return seen
        time.sleep(0.05)
    raise RuntimeError(f"waiting for {what}: {json.dumps(seen, ensure_ascii=False)[:500]}")


def size(page, width, height, scale=1):
    page.call("Emulation.setDeviceMetricsOverride", width=width, height=height, deviceScaleFactor=scale, mobile=False)
    time.sleep(0.4)


def drawn(page):
    """Wait for the thumbnails in sight."""
    end = time.time() + 20
    while time.time() < end:
        if page.js(
            "[...document.querySelectorAll('#grid .tile')].filter((t) => t.getBoundingClientRect().top < innerHeight)"
            ".every((t) => t.classList.contains('loaded'))"
        ):
            return
        time.sleep(0.1)


def shot(page, name):
    drawn(page)
    # Real time for the images just set to be decoded and painted.
    time.sleep(0.3)
    data = page.call("Page.captureScreenshot", format="png")["data"]
    os.makedirs(SHOTS, exist_ok=True)
    with open(os.path.join(SHOTS, name + ".png"), "wb") as f:
        f.write(base64.b64decode(data))


def middle(page, selector):
    left, top, width, height = page.js(
        f"(() => {{ const r = document.querySelector({json.dumps(selector)}).getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; }})()"
    )
    return left + width / 2, top + height / 2


def double_click(page, selector):
    """Two clicks at one place, which a grid that moved would miss. What the
    grid looks like between the two is given back."""
    x, y = middle(page, selector)
    page.call("Input.dispatchMouseEvent", type="mouseMoved", x=x, y=y)
    for count in (1, 2):
        page.call("Input.dispatchMouseEvent", type="mousePressed", x=x, y=y, button="left", clickCount=count)
        page.call("Input.dispatchMouseEvent", type="mouseReleased", x=x, y=y, button="left", clickCount=count)
        if count == 1:
            between = look(page)
    return between


def ctrl_click(page, selector):
    x, y = middle(page, selector)
    page.call("Input.dispatchMouseEvent", type="mousePressed", x=x, y=y, button="left", clickCount=1, modifiers=2)
    page.call("Input.dispatchMouseEvent", type="mouseReleased", x=x, y=y, button="left", clickCount=1, modifiers=2)


def tile(position):
    return f'#grid .tile[data-position="{position}"]'


def escape(page):
    page.key(27, "Escape", "Escape")


def called(page, command):
    return page.js(f"window.__calls.filter((c) => c[0] === {json.dumps(command)}).length")


def selecting(page, tmp):
    s = look(page)
    check("without a selection, the bar is there and says so", not s["bar"]["hidden"] and s["bar"]["count"] == "Aucune page sélectionnée", str(s["bar"]))
    check("without a selection, its buttons are off", all(s["disabled"][b] for b in BAR), str(s["disabled"]))
    check("no page is marked", not any(t["tick"] or t["bold"] or t["frame"] for t in s["tiles"]))

    for width, height in SIZES:
        size(page, width, height)
        before = look(page)
        between = double_click(page, tile(2))
        after = until(page, "the page view", lambda s: s["viewer"] is not None)
        check(f"{width} x {height}: a double-click on a page not selected opens that page", after["viewer"] == "3", str(after["viewer"]))
        check(
            f"{width} x {height}: selecting moves no tile",
            before["grid"] == between["grid"] and [t["box"] for t in before["tiles"]] == [t["box"] for t in between["tiles"]],
            f"{before['grid']} {between['grid']}",
        )
        check(f"{width} x {height}: the first click selected it", between["bar"]["count"] == "1 page sélectionnée", str(between["bar"]))
        check(f"{width} x {height}: the page view has no bar of selection", after["bar"]["hidden"])
        escape(page)
        until(page, "the grid", lambda s: s["viewer"] is None and not s["bar"]["hidden"])
        # Nothing selected again for the next size: Ctrl+click takes it off.
        ctrl_click(page, tile(2))
        until(page, "no selection", lambda s: not any(t["tick"] for t in s["tiles"]))
    size(page, *SIZES[0])

    page.click(tile(3))
    ctrl_click(page, tile(4))
    s = until(page, "two pages", lambda s: s["bar"]["count"] == "2 pages sélectionnées")
    check("the bar says which pages", s["bar"]["pages"] == "Pages 4 et 5", s["bar"]["pages"])
    ring = page.js(f"getComputedStyle(document.querySelector({json.dumps(tile(4))})).outlineStyle")
    check("a page clicked has no ring of the keyboard", ring == "none", ring)
    marked = [i for i, t in enumerate(s["tiles"]) if t["tick"] and t["bold"] and t["frame"]]
    plain = [i for i, t in enumerate(s["tiles"]) if not (t["tick"] or t["bold"] or t["frame"])]
    check("a selected page has a tick, a thicker frame and its number in bold; the others nothing", marked == [3, 4] and len(plain) == 10, f"{marked} {plain}")
    check("its buttons are on", not any(s["disabled"][b] for b in BAR), str(s["disabled"]))
    apart = page.js(
        f"(() => {{ const t = document.querySelector({json.dumps(tile(3))}); const a = t.querySelector('.tick').getBoundingClientRect(), "
        "b = t.querySelector('.remove').getBoundingClientRect(); return a.right < b.left; })()"
    )
    check("the tick and the × do not meet", apart)
    first = s["tiles"][:6]  # the first row at 1100 px: portrait and landscape
    check(
        "a page in landscape sits in a tile of the same size",
        len({tuple(t["box"][1:]) for t in first}) == 1 and any(t["page"][2] > t["page"][3] for t in first) and any(t["page"][2] < t["page"][3] for t in first),
        str([t["box"] for t in first]),
    )


def acting(page, tmp):
    """Each button of the two bars does what it says."""
    size(page, *SIZES[0])
    page.click(tile(0))
    page.click("#rotate-right")
    until(page, "turned right", lambda s: s["status"].startswith("Page pivotée à droite"))
    page.click("#rotate-left")
    until(page, "turned left", lambda s: s["status"].startswith("Page pivotée à gauche"))
    check("Pivoter à droite and Pivoter à gauche turn the page", True)
    out = os.path.join(tmp, "extrait.pdf")
    page.js(f"window.__saveTo = {json.dumps(out)}")
    page.click("#extract")
    until(page, "extracted", lambda s: s["status"].startswith("Extrait :"))
    check("Extraire… writes the page selected", os.path.getsize(out) > 0)
    page.click("#delete")
    s = until(page, "deleted", lambda s: len(s["tiles"]) == 11)
    check("Supprimer takes the page out, and the selection with it", s["bar"]["count"] == "Aucune page sélectionnée", str(s["bar"]))
    page.click("#undo")
    until(page, "undone", lambda s: len(s["tiles"]) == 12)
    page.click("#redo")
    until(page, "redone", lambda s: len(s["tiles"]) == 11)
    check("Annuler and Refaire act", True)
    mark = page.js("getComputedStyle(document.getElementById('doc-name'), '::after').content")
    check("a modified document says so in a word", mark == '"modifié"', mark)
    saved = os.path.join(tmp, "enregistré.pdf")
    page.js(f"window.__saveTo = {json.dumps(saved)}")
    page.click("#save")
    until(page, "saved", lambda s: s["status"].startswith("Enregistré :"))
    check("Enregistrer sous… writes the file", os.path.getsize(saved) > 0)
    page.click("#split")
    base.wait(page, "the banner of the cut", lambda s: s["split"])
    escape(page)
    check("Découper opens its banner", True)
    page.js(f"window.__picked = {json.dumps([base.candidate(MIXED, 12)])}")
    page.click("#merge")
    base.wait(page, "the banner of the merge", lambda s: s["merge"] is not None)
    check("Fusionner opens its banner", True)
    escape(page)
    # The native picker itself stays shut: the script answers « cancelled ».
    page.js(
        "(() => { const c = window.__TAURI__.core, i = c.invoke; window.__TAURI__ = {...window.__TAURI__, core: {...c, "
        "invoke: (name, args) => name === 'pick_open_file' ? (window.__calls.push([name, null]), Promise.resolve(null)) : i(name, args)}}; })()"
    )
    page.click("#open")
    check("Ouvrir asks for a file", called(page, "pick_open_file") == 1)


def keyboard(page):
    """Tab goes through the two bars, then the tiles, and the ring shows."""
    page.click(tile(1))
    page.js("document.activeElement.blur(); document.getElementById('open').focus()")
    seen = []
    for _ in range(14):
        seen.append(page.js(RING))
        page.key(9, "Tab", "Tab")
    order = [r["id"] for r in seen]
    off = look(page)["disabled"]
    wanted = [i for i in ["open", "merge", "split", "undo", "redo", "save", *BAR] if not off[i]] + ["tile 0"]
    check("Tab follows the screen: the toolbar, the bar, the tiles", order[: len(wanted)] == wanted, f"{order} {wanted}")
    weak = [r for r in seen[1:] if r["style"] != "solid" or r["width"] < 2 or r["contrast"] < 3]
    check("each has a ring, 3:1 at least against its ground", not weak, str(weak))


def layout(page, name):
    for width, height in SIZES:
        size(page, width, height)
        faults = page.js(FAULTS)
        check(f"{name}, {width} x {height}: nothing cut, nothing over anything", faults == [], "; ".join(faults))
        shot(page, f"{name}-{width}x{height}")
    names = page.js("Object.fromEntries([...document.querySelectorAll('.toolbar button, .selection-bar button')].map((b) => [b.id, [b.textContent.trim(), b.title]]))")
    check(
        f"{name}: folded, each button keeps its name and its tooltip",
        all(names[i][0] == said and names[i][1] != "" for i, said in NAMES.items()),
        str(names),
    )


def outlined(path, count):
    """`count` small pages and one bookmark."""
    base.labelled(path, "P", count)
    data = open(path, "rb").read()
    data = data[: data.rindex(b"xref\n0 ")]
    root = b"<< /Type /Catalog /Pages 2 0 R >>"
    n = 3 + 2 * count
    data = data.replace(root, f"<< /Type /Catalog /Pages 2 0 R /Outlines {n} 0 R >>".encode(), 1)
    data += f"{n} 0 obj\n<< /Type /Outlines /First {n + 1} 0 R /Last {n + 1} 0 R /Count 1 >>\nendobj\n".encode()
    data += f"{n + 1} 0 obj\n<< /Title (Partie) /Parent {n} 0 R /Dest [3 0 R /Fit] >>\nendobj\n".encode()
    offsets = {int(m.group(1)): m.start() for m in re.finditer(rb"(?m)^(\d+) 0 obj$", data)}
    start = len(data)
    data += f"xref\n0 {n + 2}\n0000000000 65535 f \n".encode() + b"".join(f"{offsets[i]:010} 00000 n \n".encode() for i in range(1, n + 2))
    data += f"trailer\n<< /Size {n + 2} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n".encode()
    with open(path, "wb") as f:
        f.write(data)
    return path


def faultless(page, name, width, height, allowed=()):
    faults = [f for f in page.js(FAULTS) if not f.startswith(allowed or ("\0",))]
    check(f"{name}, {width} x {height}: nothing cut, nothing over anything", faults == [], "; ".join(faults))


NAME_CUT = ("#doc-name-text cut", "#status-text cut", "#selection-pages cut")  # on purpose, whole in their tooltips


def long_document(page):
    """A thousand pages, with the bookmarks beside them."""
    size(page, *SIZES[0])
    page.click(tile(0))
    page.key(46, "Delete", "Delete")
    until(page, "1009 pages", lambda s: len(s["tiles"]) == 1009, timeout=40)
    page.click("#outline-toggle")
    moved = []
    for width in (1060, 1080, 1100, 1120):
        size(page, width, 760)
        page.js(f"document.querySelector({json.dumps(tile(1000))}).scrollIntoView({{block: 'center'}})")
        boxes = []
        for position in (1000, 999):
            page.click(tile(position))
            boxes.append(page.js("[...document.querySelectorAll('#grid .tile')].slice(990).map((t) => t.getBoundingClientRect().top + document.getElementById('grid-root').scrollTop)"))
        ctrl_click(page, tile(999))
        boxes.append(page.js("[...document.querySelectorAll('#grid .tile')].slice(990).map((t) => t.getBoundingClientRect().top + document.getElementById('grid-root').scrollTop)"))
        if not boxes[0] == boxes[1] == boxes[2]:
            moved.append(width)
    check("labels of four digits: selecting moves no row", moved == [], str(moved))
    page.click("#outline-toggle")
    page.js("document.activeElement.blur()")
    page.click(tile(1000))
    page.enter()
    until(page, "page 1001 in the page view", lambda s: s["viewer"] == "1001")
    inside = page.js(
        "(() => { const l = document.querySelector('.tile.current .label').getBoundingClientRect(), "
        "t = document.querySelector('.tile.current').getBoundingClientRect(); return l.left >= t.left && l.right <= t.right; })()"
    )
    check("beside the page view, the pill of a long number stays in its tile", inside)
    escape(page)
    until(page, "the grid", lambda s: s["viewer"] is None)
    ctrl_click(page, tile(1000))
    page.js("document.activeElement.blur()")
    for select in ("none", "all"):
        if select == "all":
            page.ctrl("a")
            until(page, "every page", lambda s: s["bar"]["count"] == "1009 pages sélectionnées")
        for width, height in [(640, 400), (799, 600), (800, 600), (840, 600), (900, 600), (1100, 760)]:
            size(page, width, height)
            faultless(page, f"1009 pages, {select} selected, bookmarks", width, height, NAME_CUT)


def banners(page, tmp, other):
    """A long name without a space, and every banner that sets something up."""
    size(page, *SIZES[0])
    page.click(tile(0))
    page.click("#rotate-right")
    until(page, "turned", lambda s: s["status"].startswith("Page pivotée"))
    overflow = "(() => { const n = document.getElementById('notices'); return n.scrollWidth - n.clientWidth; })()"
    page.js(
        "(() => { const c = window.__TAURI__.core, i = c.invoke; window.__TAURI__ = {...window.__TAURI__, core: {...c, "
        f"invoke: (name, args) => name === 'pick_open_file' ? Promise.resolve({json.dumps(other)}) : i(name, args)}}}}; }})()"
    )
    page.js("document.activeElement.blur()")
    page.ctrl("o")
    base.wait(page, "the question", lambda s: any(n[0] == "warn" or "modif" in n[1] for n in s["notices"]))

    def each(name):
        for width, height in SIZES:
            size(page, width, height)
            faultless(page, name, width, height, NAME_CUT)
            check(f"{name}, {width} x {height}: the banners do not scroll sideways", page.js(overflow) <= 0, str(page.js(overflow)))
            shot(page, f"{name.replace(' ', '-')}-{width}x{height}")

    each("the question and a long name")
    page.js("document.activeElement.blur()")
    page.ctrl("d")
    base.wait(page, "the cut", lambda s: s["split"])
    each("the question and the cut")
    base.ask_merge(page, [base.candidate(MIXED, 12), base.candidate(other, 3)])
    each("the question and the merge")
    names = page.js("[...document.querySelectorAll('.merge-name')].map((e) => e.getBoundingClientRect().width)")
    check("the merge: the name of each file has room", min(names) > 90, str(names))
    # The scales of Windows: the same window, fewer pixels of the sheet.
    for scale in (1.25, 1.5, 2):
        width, height = max(640, round(1100 / scale)), max(400, round(760 / scale))
        size(page, width, height, scale)
        faultless(page, f"scale {scale:.0%}", width, height, NAME_CUT)
    size(page, *SIZES[1])
    page.js(
        "(() => { const b = document.getElementById('link-bar'); b.hidden = false; "
        "b.innerHTML = '<div class=\"notice info\"><span>Ce lien mène à <span class=\"site\">exemple.org</span> : </span>"
        "<span class=\"address\"></span><span class=\"choices\"><button>Ouvrir dans le navigateur</button><button>Fermer</button></span></div>'; "
        "b.querySelector('.address').textContent = 'https://exemple.org/' + 'a'.repeat(8000); document.getElementById('notices').replaceChildren(); })()"
    )
    seen = page.js("(() => { const r = document.querySelector('#link-bar .choices').getBoundingClientRect(); return [r.bottom, r.right]; })()")
    check("an address of 8000 characters leaves its buttons in the window", seen[0] < 400 and seen[1] < 640, str(seen))


def main():
    if not os.path.exists(base.EXE):
        sys.exit(f"{base.EXE} missing: python tools/build_ui.py, then cargo build -p fyp-app")
    tmp = tempfile.mkdtemp(prefix="fyp-pages-screen-")
    try:
        proc, page = base.launch(MIXED)
        try:
            until(page, "twelve tiles", lambda s: len(s["tiles"]) == 12, timeout=40)
            layout(page, "pages")
            selecting(page, tmp)
            layout(page, "pages-selection")
            keyboard(page)
            acting(page, tmp)
        finally:
            base.stop(proc)
        proc, page = base.launch(os.path.join(base.FIXTURES, "outline.pdf"))
        try:
            until(page, "the document with bookmarks", lambda s: len(s["tiles"]) > 0, timeout=40)
            end = time.time() + 10
            while time.time() < end and page.js("document.getElementById('outline').hidden"):
                time.sleep(0.1)
            page.click(tile(0))
            layout(page, "signets")
            page.click("#outline-toggle")
            check("Signets folds its panel", page.js("document.getElementById('outline').hidden"))
        finally:
            base.stop(proc)
        proc, page = base.launch(outlined(os.path.join(tmp, "long.pdf"), 1010))
        try:
            until(page, "1010 tiles", lambda s: len(s["tiles"]) == 1010, timeout=60)
            end = time.time() + 10
            while time.time() < end and page.js("document.getElementById('outline').hidden"):
                time.sleep(0.1)
            long_document(page)
        finally:
            base.stop(proc)
        name = os.path.join(tmp, "Rapport_annuel_2026_" + "version_finale_" * 6 + ".pdf")
        shutil.copy(MIXED, name)
        proc, page = base.launch(name)
        try:
            until(page, "the long name", lambda s: len(s["tiles"]) == 12, timeout=40)
            banners(page, tmp, base.labelled(os.path.join(tmp, "Autre_" + "document_" * 9 + ".pdf"), "Z", 3))
        finally:
            base.stop(proc)
        proc, page = base.launch(base.labelled(os.path.join(tmp, "une.pdf"), "U", 1))
        try:
            until(page, "one page", lambda s: len(s["tiles"]) == 1, timeout=40)
            page.click(tile(0))
            page.click("#delete")
            s = base.wait(page, "the refusal", lambda s: len(s["notices"]) == 1)
            check("the only page cannot be deleted, and the window says why", "au moins une page" in s["notices"][0][1], str(s["notices"]))
        finally:
            base.stop(proc)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)
    failed = [name for name, ok in base.RESULTS if not ok]
    print(f"\n{len(base.RESULTS) - len(failed)}/{len(base.RESULTS)} checks passed")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
