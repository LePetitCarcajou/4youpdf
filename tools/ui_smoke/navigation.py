"""Bookmarks and links in the window (session v0.6.0-B), driven by script.

What runs for real: the interface, the keyboard and the mouse (synthetic
events of the debugging port), the Rust commands `outline`, `page_links`
and `open_link`, and the guard that keeps the window from navigating. Only
the opening of an allowed web address is stubbed, so that no browser
opens: the address the page would send is recorded instead. An address the
Rust side must refuse is sent to it for real.

Checks:
- the panel of bookmarks of tests/fixtures/outline.pdf: its lines, their
  levels, F6 and its button; a click on a bookmark shows its page; a
  bookmark without target is greyed and goes nowhere; a web bookmark shows
  its banner, which only its button would open;
- the links of tests/fixtures/links.pdf over the page shown: an internal
  link goes to its page, a web link shows its banner and its site, its
  button asks the Rust side to open that address and nothing else, Échap
  closes the banner, /Launch and javascript: go nowhere;
- a link to a page deleted from the order goes nowhere and says so;
- `open_link` refuses javascript:, file: and others, whatever the page
  sends;
- a press on a link of a page zoomed in that moves drags the page and
  does not follow the link;
- Échap on the banner gives the focus back to what had it;
- the window does not navigate: `location.href = "https://…"`, a link
  clicked, a form submitted, `window.open` leave it on the interface;
- the window downloads nothing: a click on `<a download>` (`data:`, `blob:`,
  a file of the interface) writes nothing to the Downloads folder. Files
  that a faulty build writes there, `fyp-navigation-<pid>-…` only, are
  deleted;
- the page, and a frame it creates, have no file picker of the browser
  (`showSaveFilePicker` and the two others) nor file handles from a drop
  (session v0.6.1-F); none is called: a faulty build would open a dialog;
- nothing the page tries reaches the network (session v0.6.1-F): WebRTC by
  UDP, by TCP and from a frame, `preconnect` by address and by name,
  `prerender`, `fetch`, a frame, a form, a navigation. Each aims at a
  listener of this script on 127.0.0.1, so that a faulty build sends nothing
  further; the script first reaches a listener of each kind itself;
- the links of tests/fixtures/links-trapped.pdf (session v0.6.1-C): a
  `mailto:` that asks for an attachment and a web address without a host
  show no banner and say why; the ordinary ones after them do.

Needs a development build that embeds the current interface:

    python tools/build_ui.py
    cargo build -p fyp-app
    python tools/ui_smoke/navigation.py [path/to/fyp-app.exe]

No other 4YouPDF may run: instances share the WebView2 profile. Windows
only. Exit status 1 when a check fails.
"""

import json
import os
import select
import shutil
import socket
import sys
import time
import urllib.request
import winreg

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import merge_pages as base  # noqa: E402

check = base.check
W = os.path.join(base.ROOT, "target", "ui_smoke", "navigation")

# `open_link` with an address the page may open is recorded, not sent: no
# browser opens. Anything else still goes to the Rust side.
OPENER = r"""
(() => {
  const inner = window.__TAURI__.core.invoke;
  window.__opened = [];
  window.__TAURI__ = {
    ...window.__TAURI__,
    core: {
      ...window.__TAURI__.core,
      invoke: (command, args) => command === "open_link" && window.__stubOpen
        ? (window.__opened.push(args.address), Promise.resolve(null))
        : inner(command, args),
    },
  };
  window.__stubOpen = true;
  return true;
})()
"""

NAV = r"""
(() => {
  const outline = document.getElementById("outline");
  const bar = document.getElementById("link-bar");
  const viewer = document.getElementById("viewer");
  // The window navigated away: nothing of the interface left to read.
  if (outline === null || bar === null || viewer === null) {
    return { outline: null, toggle: null, viewer: null, links: [], bar: null, status: "", href: location.href, opened: [] };
  }
  return {
    outline: outline.hidden ? null : [...outline.querySelectorAll("#outline-list button")].map((b) => ({
      title: b.textContent,
      pad: parseInt(b.style.paddingLeft, 10),
      unsupported: b.classList.contains("unsupported"),
      tip: b.title,
    })),
    toggle: document.getElementById("outline-toggle").hidden ? null : document.getElementById("outline-toggle").getAttribute("aria-pressed"),
    viewer: viewer.hidden ? null : document.getElementById("viewer-number").value,
    links: [...document.querySelectorAll("#viewer-page .viewer-links button")].map((b) => b.title),
    bar: bar.hidden ? null : {
      site: bar.querySelector(".site")?.textContent ?? "",
      address: bar.querySelector(".address")?.textContent ?? "",
      button: bar.querySelector("button.primary")?.textContent ?? "",
    },
    status: document.getElementById("status-text").textContent,
    href: location.href,
    opened: window.__opened ?? [],
  };
})()
"""


def nav(page):
    return page.js(NAV)


def wait_nav(page, what, predicate, timeout=20.0):
    end = time.time() + timeout
    last = None
    while time.time() < end:
        last = nav(page)
        if predicate(last):
            return last
        time.sleep(0.1)
    raise RuntimeError(f"waiting for {what}: {json.dumps(last, ensure_ascii=False)[:600]}")


def f6(page):
    page.key(0x75, "F6", "F6")


def escape(page):
    page.key(27, "Escape", "Escape")


def targets():
    with urllib.request.urlopen(f"http://127.0.0.1:{base.PORT}/json/list", timeout=2) as r:
        return [t.get("url", "") for t in json.load(r) if t.get("type") == "page"]


def open_view(page, position):
    """Show the page at `position` by the keyboard: Enter on its tile. A
    synthetic click on a tile may start a drag (docs/backlog-technique.md)."""
    page.js(f"document.querySelector('#grid .tile[data-position=\"{position}\"]').focus()")
    page.enter()


def center(page, selector):
    r = page.js(
        f"(() => {{ const r = document.querySelector({json.dumps(selector)}).getBoundingClientRect(); "
        "return [r.left + r.width / 2, r.top + r.height / 2]; })()"
    )
    return r[0], r[1]


def drag(page, x, y, dx, dy, steps=10):
    page.call("Input.dispatchMouseEvent", type="mouseMoved", x=x, y=y)
    page.call("Input.dispatchMouseEvent", type="mousePressed", x=x, y=y, button="left", clickCount=1)
    for i in range(1, steps + 1):
        page.call("Input.dispatchMouseEvent", type="mouseMoved", x=x + dx * i / steps, y=y + dy * i / steps, button="left", buttons=1)
    page.call("Input.dispatchMouseEvent", type="mouseReleased", x=x + dx, y=y + dy, button="left", clickCount=1)


def focused(page):
    return page.js(
        "(() => { const e = document.activeElement; return e === null ? '' : "
        "e.tagName + (e.id ? '#' + e.id : '') + ':' + (e.textContent || '').slice(0, 40); })()"
    )


def downloads_folder():
    """The Downloads folder of the user, wherever it was moved."""
    key = r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders"
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key) as k:
            value, _ = winreg.QueryValueEx(k, "{374DE290-123F-4565-9164-39C4925E467B}")
        return os.path.expandvars(value)
    except OSError:
        return os.path.join(os.path.expanduser("~"), "Downloads")


PICKERS = r"""
(() => {
  const names = ["showSaveFilePicker", "showOpenFilePicker", "showDirectoryPicker"];
  const frame = document.createElement("iframe");
  document.body.append(frame);
  const found = [["page", window], ["frame", frame.contentWindow]].flatMap(([where, w]) => [
    ...names.filter((name) => name in w).map((name) => `${where}: ${name}`),
    ...("getAsFileSystemHandle" in w.DataTransferItem.prototype ? [`${where}: getAsFileSystemHandle`] : []),
  ]);
  frame.remove();
  return found;
})()
"""

# Ways out of the page, `{port}` being a listener of this script. The last
# two leave the page of a faulty build in an unknown state.
NETWORK = {
    "WebRTC by UDP": "rtc(window, 'stun:127.0.0.1:{port}')",
    "WebRTC by TCP": "rtc(window, 'turn:127.0.0.1:{port}?transport=tcp')",
    "WebRTC from a frame": "rtc(frame().contentWindow, 'stun:127.0.0.1:{port}')",
    "preconnect": "link('preconnect', 'http://127.0.0.1:{port}/')",
    "preconnect by name": "link('preconnect', 'http://localhost:{port}/')",
    "prerender": "link('prerender', 'http://127.0.0.1:{port}/')",
    "fetch": "fetch('http://127.0.0.1:{port}/').catch(() => 0)",
    "a frame": "frame().src = 'http://127.0.0.1:{port}/'",
    "a form": "form('http://127.0.0.1:{port}/')",
    "a navigation": "location.href = 'http://127.0.0.1:{port}/'",
}

NETWORK_TOOLS = r"""
window.frame = () => document.body.appendChild(document.createElement("iframe"));
window.link = (rel, href) => {
  document.head.append(Object.assign(document.createElement("link"), { rel, href, crossOrigin: "anonymous" }));
};
window.form = (action) => document.body.appendChild(Object.assign(document.createElement("form"), { action })).submit();
window.rtc = (w, urls) => {
  const c = new w.RTCPeerConnection({ iceServers: [{ urls, username: "u", credential: "c" }] });
  (window.__connections ??= []).push(c);
  c.createDataChannel("x");
  c.createOffer().then((offer) => c.setLocalDescription(offer));
};
true
"""


def listeners():
    """A UDP and a TCP socket on the same free port of 127.0.0.1."""
    while True:
        udp = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        tcp = socket.socket()
        try:
            udp.bind(("127.0.0.1", 0))
            tcp.bind(udp.getsockname())
            tcp.listen(5)
            return udp, tcp
        except OSError:  # the TCP port is taken or reserved
            udp.close()
            tcp.close()


def check_listeners():
    """Silence proves something only if the listeners hear."""
    udp, tcp = listeners()
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as sender:
        sender.sendto(b"x", udp.getsockname())
    with socket.create_connection(tcp.getsockname(), timeout=2):
        heard = []
        for s in (udp, tcp):
            heard.append(select.select([s], [], [], 2)[0] == [s])
    udp.close()
    tcp.close()
    check("the listeners hear a packet and a connection", all(heard), str(heard))


def check_network(page):
    check_listeners()
    page.js(NETWORK_TOOLS)
    kind = page.js("typeof RTCPeerConnection")
    check("WebRTC is there to be tried", kind == "function", kind)
    sockets = {}
    for name, code in NETWORK.items():
        udp, tcp = listeners()
        sockets[udp] = sockets[tcp] = name
        page.js(f"void ({code.replace('{port}', str(udp.getsockname()[1]))})")
        time.sleep(0.1)
    reached = set()
    end = time.time() + 5.0
    while time.time() < end:
        for s in select.select(list(sockets), [], [], 0.5)[0]:
            reached.add(sockets.pop(s))
            s.close()
    for s in sockets:
        s.close()
    for name in NETWORK:
        check(f"{name} reaches no host", name not in reached)


DOWNLOADS = {
    "data": "'data:text/plain,x'",
    "blob": "URL.createObjectURL(new Blob(['x'], { type: 'text/plain' }))",
    "interface": "'/index.html'",
}


def check_download(page, name, folder):
    """One per window: WebView2 stops the second download of a page by itself,
    which would prove nothing."""
    file = f"fyp-navigation-{os.getpid()}-{name}.txt"
    page.js(
        f"(() => {{ const a = document.createElement('a'); a.href = {DOWNLOADS[name]}; a.download = '{file}'; "
        "document.body.append(a); a.click(); a.remove(); return true; })()"
    )
    time.sleep(2.0)
    written = os.path.join(folder, file)
    found = os.path.exists(written)
    if found:
        os.remove(written)
    check(f"<a download> writes nothing to Downloads ({name})", not found, written)


def click_link(page, index):
    page.click(f"#viewer-page .viewer-links button:nth-child({index + 1})")


def main():
    if not os.path.exists(base.EXE):
        sys.exit(f"{base.EXE} missing: python tools/build_ui.py, then cargo build -p fyp-app")
    if os.path.exists(W):
        shutil.rmtree(W)
    os.makedirs(W)
    outline = os.path.join(W, "outline.pdf")
    links = os.path.join(W, "links.pdf")
    trapped = os.path.join(W, "links-trapped.pdf")
    shutil.copy(os.path.join(base.FIXTURES, "outline.pdf"), outline)
    shutil.copy(os.path.join(base.FIXTURES, "links.pdf"), links)
    shutil.copy(os.path.join(base.FIXTURES, "links-trapped.pdf"), trapped)

    # -- Bookmarks ---------------------------------------------------------
    proc, page = base.launch(outline)
    try:
        page.js(OPENER)
        base.wait(page, "outline.pdf open", lambda s: s["tiles"] == [0, 1, 2], timeout=40)
        n = wait_nav(page, "the bookmarks", lambda n: n["outline"] is not None and len(n["outline"]) == 6)
        titles = [line["title"] for line in n["outline"]]
        check("the panel lists the six bookmarks in order", titles[0] == "Chapitre 1" and titles[4] == "Chapitre 2", json.dumps(titles, ensure_ascii=False))
        pads = [line["pad"] for line in n["outline"]]
        check("each bookmark is indented by its level", pads[0] < pads[1] < pads[2] and pads[3] == pads[1] and pads[4] == pads[0], str(pads))
        check("the button « Signets » is shown, pressed", n["toggle"] == "true")
        check("a bookmark without target is greyed, its reason in its tooltip", n["outline"][5]["unsupported"] and "non suivi" in n["outline"][5]["tip"], json.dumps(n["outline"][5], ensure_ascii=False))

        # From the keyboard, in the grid: Échap gives the focus back.
        page.js("document.querySelector('#outline-list button:nth-child(4)').focus()")
        before = focused(page)
        page.enter()
        wait_nav(page, "the banner from the keyboard", lambda n: n["bar"] is not None)
        escape(page)
        n = wait_nav(page, "the banner closed", lambda n: n["bar"] is None)
        check("Échap on a banner opened from the grid gives the focus back", focused(page) == before and n["viewer"] is None, f"{before} / {focused(page)}")

        page.click("#outline-list button:nth-child(2)")
        n = wait_nav(page, "page 2 shown", lambda n: n["viewer"] == "2")
        check("a click on « Section 1.1 » shows page 2", n["viewer"] == "2")
        page.click("#outline-list button:nth-child(5)")
        n = wait_nav(page, "page 3 shown", lambda n: n["viewer"] == "3")
        check("a click on « Chapitre 2 », in the page view, shows page 3", n["viewer"] == "3")
        page.click("#outline-list button:nth-child(6)")
        time.sleep(0.4)
        n = nav(page)
        check("a bookmark without target goes nowhere, and says why", n["viewer"] == "3" and n["status"].startswith("Lien non suivi"), n["status"])
        page.click("#outline-list button:nth-child(4)")
        n = wait_nav(page, "the banner of the web bookmark", lambda n: n["bar"] is not None)
        check("a web bookmark shows its banner, site apart", n["bar"]["site"] == "example.org" and n["bar"]["address"] == "https://example.org/", json.dumps(n["bar"]))
        check("nothing opened before its button is pressed", n["opened"] == [])
        escape(page)
        n = wait_nav(page, "the banner closed", lambda n: n["bar"] is None)
        check("Échap closes the banner, the view stays", n["viewer"] == "3" and n["opened"] == [])

        f6(page)
        n = wait_nav(page, "the panel folded", lambda n: n["outline"] is None)
        check("F6 folds the panel, its button stays", n["toggle"] == "false")
        page.click("#outline-toggle")
        n = wait_nav(page, "the panel back", lambda n: n["outline"] is not None)
        check("the button « Signets » shows it again", n["toggle"] == "true")
    finally:
        base.stop(proc)

    # -- Links -------------------------------------------------------------
    proc, page = base.launch(links)
    try:
        page.js(OPENER)
        base.wait(page, "links.pdf open", lambda s: s["tiles"] == [0, 1], timeout=40)
        n = nav(page)
        check("a document without bookmarks has no panel and no button", n["outline"] is None and n["toggle"] is None)
        open_view(page, 0)
        n = wait_nav(page, "the links of page 1", lambda n: n["viewer"] == "1" and len(n["links"]) == 5)
        check("page 1 has its five links over it", len(n["links"]) == 5, json.dumps(n["links"], ensure_ascii=False))
        check("a link says where it leads", n["links"][0] == "Aller à la page 2" and n["links"][2] == "Lien vers example.org", json.dumps(n["links"], ensure_ascii=False))

        click_link(page, 0)
        n = wait_nav(page, "page 2 by its link", lambda n: n["viewer"] == "2")
        check("an internal link shows its page", n["viewer"] == "2")
        page.key(36, "Home", "Home")
        wait_nav(page, "page 1 again", lambda n: n["viewer"] == "1" and len(n["links"]) == 5)

        click_link(page, 3)
        time.sleep(0.4)
        n = nav(page)
        check("a /Launch link goes nowhere", n["viewer"] == "1" and n["bar"] is None and "Lien non suivi" in n["status"], n["status"])
        click_link(page, 4)
        time.sleep(0.4)
        n = nav(page)
        check("a javascript: link goes nowhere", n["viewer"] == "1" and n["bar"] is None and "Lien non suivi" in n["status"], n["status"])

        # Zoomed in, a press on a link that moves drags the page.
        for _ in range(4):
            page.click("#viewer-zoom-in")
        time.sleep(0.5)
        # Zoomed in, the top of the page is above the window: bring it
        # down, from a place without a link, so that the link shows.
        x, y = center(page, "#viewer-stage")
        drag(page, x, y, 250, 450)
        time.sleep(0.3)
        start = page.js("document.getElementById('viewer-page').style.transform")
        x, y = center(page, "#viewer-page .viewer-links button:nth-child(1)")
        drag(page, x, y, -150, 100)
        time.sleep(0.4)
        n = nav(page)
        moved = page.js("document.getElementById('viewer-page').style.transform")
        check("a drag that starts on a link moves the page", moved != start, f"{start} → {moved}")
        check("and does not follow the link", n["viewer"] == "1" and n["bar"] is None, json.dumps(n["viewer"]))
        x, y = center(page, "#viewer-page .viewer-links button:nth-child(1)")
        drag(page, x, y, 2, 1, steps=1)
        n = wait_nav(page, "page 2 by a press that stayed put", lambda n: n["viewer"] == "2")
        check("a press on it that stays put follows it", n["viewer"] == "2")
        page.click("#viewer-zoom-level")
        page.key(36, "Home", "Home")
        wait_nav(page, "page 1 again", lambda n: n["viewer"] == "1" and len(n["links"]) == 5)

        click_link(page, 2)
        n = wait_nav(page, "the banner of the web link", lambda n: n["bar"] is not None)
        check("a web link shows its banner and its site", n["bar"]["site"] == "example.org" and n["bar"]["address"] == "https://example.org/guide", json.dumps(n["bar"]))
        check("the button is « Ouvrir dans le navigateur »", n["bar"]["button"] == "Ouvrir dans le navigateur")
        page.click("#link-bar button.primary")
        n = wait_nav(page, "the address handed over", lambda n: n["opened"] != [])
        check("its button sends that address, and that one only", n["opened"] == ["https://example.org/guide"], json.dumps(n["opened"]))
        check("the banner goes once the address is handed over", n["bar"] is None)
        check("the window stayed on the interface", n["href"].startswith("http://tauri.localhost/"), n["href"])

        # A link to a page deleted from the order.
        escape(page)
        base.wait(page, "the grid", lambda s: True)
        page.js("document.getElementById('viewer-close').click()")
        # A right-click alone selects the tile it is on.
        page.click('#grid .tile[data-position="1"]', button="right")
        escape(page)
        page.key(46, "Delete", "Delete")
        base.wait(page, "page 2 deleted", lambda s: s["tiles"] == [0])
        open_view(page, 0)
        wait_nav(page, "page 1 and its links", lambda n: n["viewer"] == "1" and len(n["links"]) == 5)
        click_link(page, 0)
        time.sleep(0.4)
        n = nav(page)
        check("a link to a deleted page goes nowhere and says so", n["viewer"] == "1" and "supprimée" in n["status"], n["status"])

        # The Rust side refuses what the page should never send.
        page.js("window.__stubOpen = false")
        for refused in ["javascript:alert(1)", "file:///C:/Windows/System32/notepad.exe", "ms-settings:", "https://exemple.fr/a b"]:
            r = page.js(
                f"window.__TAURI__.core.invoke('open_link', {{ address: {json.dumps(refused)} }}).then(() => 'opened', (e) => e.message ?? String(e))",
                wait=True,
            )
            check(f"open_link refuses {refused}", isinstance(r, str) and r.startswith("adresse non ouverte"), str(r))

        # The page has no way of its own to the files.
        pickers = page.js(PICKERS)
        check("the page has no file picker of the browser", pickers == [], str(pickers))

        # The window never navigates.
        before = targets()
        page.js("location.href = 'https://example.org/'; true")
        time.sleep(1.5)
        n = nav(page)
        check("location.href to the web is refused", n["href"].startswith("http://tauri.localhost/"), n["href"])
        page.js(
            "(() => { const a = document.createElement('a'); a.href = 'https://example.org/'; document.body.append(a); a.click(); a.remove(); return true; })()"
        )
        time.sleep(1.0)
        check("a link of the page clicked is refused", nav(page)["href"].startswith("http://tauri.localhost/"))
        page.js("location.href = 'file:///C:/Windows/win.ini'; true")
        time.sleep(1.0)
        check("a file: address is refused", nav(page)["href"].startswith("http://tauri.localhost/"))
        page.js(
            "(() => { const f = document.createElement('form'); f.action = 'https://example.org/'; f.method = 'get'; "
            "document.body.append(f); f.submit(); return true; })()"
        )
        time.sleep(1.0)
        check("a form submitted to the web is refused", nav(page)["href"].startswith("http://tauri.localhost/"))
        opened = page.js("String(window.open('https://example.org/'))")
        time.sleep(1.0)
        check("window.open opens no window", opened == "null" and len(targets()) == len(before), f"{opened} {targets()}")
        check("the interface still answers", page.js("document.getElementById('viewer-number').value") == "1")
    finally:
        base.stop(proc)

    # -- Downloads ---------------------------------------------------------
    folder = downloads_folder()
    check("the Downloads folder is found", os.path.isdir(folder), folder)
    for name in DOWNLOADS:
        proc, page = base.launch(links)
        try:
            base.wait(page, "links.pdf open", lambda s: s["tiles"] == [0, 1], timeout=40)
            check_download(page, name, folder)
        finally:
            base.stop(proc)

    # -- Network -----------------------------------------------------------
    proc, page = base.launch(links)
    try:
        base.wait(page, "links.pdf open", lambda s: s["tiles"] == [0, 1], timeout=40)
        check_network(page)
    finally:
        base.stop(proc)

    # -- Trapped links -----------------------------------------------------
    proc, page = base.launch(trapped)
    try:
        page.js(OPENER)
        base.wait(page, "links-trapped.pdf open", lambda s: s["tiles"] == [0], timeout=40)
        open_view(page, 0)
        n = wait_nav(page, "the trapped links", lambda n: n["viewer"] == "1" and len(n["links"]) == 6)
        for index, what, why in [
            (0, "a mailto: with attach=", "joindre un fichier"),
            (1, "a mailto: with an attachment= in disguise", "joindre un fichier"),
            (2, "http:///C:/…", "aucun site"),
            (3, "https://:443/", "aucun site"),
        ]:
            click_link(page, index)
            time.sleep(0.4)
            n = nav(page)
            check(f"{what} shows no banner and says why", n["bar"] is None and why in n["status"] and why in n["links"][index], f"{n['bar']} {n['status']} {n['links'][index]}")
        for index, address, button in [
            (4, "mailto:a@exemple.fr?subject=Bonjour&body=A%20bient%C3%B4t", "Ouvrir dans la messagerie"),
            (5, "https://example.org/", "Ouvrir dans le navigateur"),
        ]:
            click_link(page, index)
            n = wait_nav(page, f"the banner of {address}", lambda n: n["bar"] is not None)
            check(f"{address} keeps its banner", n["bar"]["address"] == address and n["bar"]["button"] == button, json.dumps(n["bar"]))
            escape(page)
            wait_nav(page, "the banner closed", lambda n: n["bar"] is None)
            time.sleep(0.4)  # the page takes back the room of the banner
        check("nothing was opened", nav(page)["opened"] == [])
        # Straight to the Rust side, unless a check failed: a faulty build
        # would open the mail program or the browser for real.
        if all(ok for _, ok in base.RESULTS):
            page.js("window.__stubOpen = false")
            for refused in ["mailto:a@exemple.fr?attach=C:/x", "http:///C:/x"]:
                r = page.js(
                    f"window.__TAURI__.core.invoke('open_link', {{ address: {json.dumps(refused)} }}).then(() => 'opened', (e) => e.message ?? String(e))",
                    wait=True,
                )
                check(f"open_link refuses {refused}", isinstance(r, str) and r.startswith("adresse non ouverte"), str(r))
    finally:
        base.stop(proc)
    passed = sum(1 for _, ok in base.RESULTS if ok)
    print(f"\n{passed}/{len(base.RESULTS)} checks passed")
    return 0 if passed == len(base.RESULTS) else 1


if __name__ == "__main__":
    sys.exit(main())
