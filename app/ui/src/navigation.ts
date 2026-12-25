// Bookmarks and links, as data: where a bookmark or a link leads in the
// order on screen, and, for a web address, the site it leads to, shown
// apart from the whole address before anyone opens it (ADR 0004: the
// effect is shown before it is applied). `main.ts` and `viewer.ts` draw
// them; `tests/navigation.test.ts` checks them without a DOM.
//
// A page is named by its index in the document, which the Rust side knows;
// the window shows the pages in an order of its own, where a page may have
// been moved or deleted. A web address opens only from its banner, by the
// Rust side, which checks it again (ADR 0006): nothing here opens anything.

import type { Destination } from "./api.js";

/// Where following a bookmark or a link takes the window.
export type Follow =
  /// The page at `position` in the order on screen.
  | { kind: "go"; position: number }
  /// Nowhere: the page was deleted from the order. `page` counts from 1.
  | { kind: "deleted"; page: number }
  /// The banner of a web address, which only its button opens.
  | { kind: "web"; address: string; site: Site }
  /// Nowhere, and why.
  | { kind: "unsupported"; reason: string };

/// The site a web address leads to: what the banner sets apart.
export interface Site {
  /// The part to read first: `autre-site.com` for
  /// `https://exemple.fr.autre-site.com/…`, an address for `mailto:`.
  readonly name: string;
  /// What the name is: a site, or a mail address.
  readonly kind: "site" | "mail";
}

/// Where `destination` takes the window, whose pages are shown in `order`
/// (indices into the document).
export function follow(destination: Destination, order: readonly number[]): Follow {
  switch (destination.kind) {
    case "page": {
      const position = order.indexOf(destination.page);
      return position < 0 ? { kind: "deleted", page: destination.page + 1 } : { kind: "go", position };
    }
    case "web":
      return { kind: "web", address: destination.address, site: siteOf(destination.address) };
    case "unsupported":
      return { kind: "unsupported", reason: destination.reason };
  }
}

/// A sentence for the status bar or a tooltip: where `destination` leads.
export function describe(destination: Destination, order: readonly number[]): string {
  const where = follow(destination, order);
  switch (where.kind) {
    case "go":
      return `Aller à la page ${where.position + 1}`;
    case "deleted":
      return `La page ${where.page} du document a été supprimée : ce lien ne mène plus nulle part`;
    case "web":
      return where.site.kind === "mail" ? `Écrire à ${where.site.name}` : `Lien vers ${where.site.name}`;
    case "unsupported":
      return `Non suivi : ${where.reason}`;
  }
}

/// Second-level labels under which a country lets anyone register a name:
/// `exemple.co.uk` is a site of its own, `co.uk` is not. Not the public
/// suffix list, which would change with every release of it: the common
/// cases, so that the name shown is never shorter than the one registered.
const SECOND_LEVEL = new Set([
  "ac", "asso", "co", "com", "edu", "gob", "gouv", "gov", "govt", "ltd", "me", "mil", "net", "nic", "nom", "or", "org", "plc", "sch",
]);

/// The site `address` leads to. For `http` and `https`, the host without
/// what could disguise it: the user name before `@`, the port, a trailing
/// dot, `%XX` escapes of ASCII, and the labels in front of the name
/// registered (`https://banque.fr.autre-site.com/` leads to
/// `autre-site.com`). An address by number is shown whole. The name shown
/// is ASCII only: an escape of anything else stays as it is (`%d0%b0pple.com`,
/// not `аpple.com`), like a name in Punycode (`xn--…`), so that a
/// look-alike shows and no direction or invisible character reorders it;
/// only the dots of other scripts (`。`, `．`, `｡`), which the browser reads
/// as dots, become dots. For `mailto:`, the first address, read the same
/// way. Anything else: the address itself.
export function siteOf(address: string): Site {
  const colon = address.indexOf(":");
  const scheme = colon < 0 ? "" : address.slice(0, colon).toLowerCase();
  const rest = address.slice(colon + 1);
  if (scheme === "mailto") {
    const first = decode(rest.split(/[?,;]/)[0] ?? "").trim();
    return { name: first.toLowerCase() || address, kind: "mail" };
  }
  if ((scheme === "http" || scheme === "https") && rest.startsWith("//")) {
    // The authority: up to the path, the query or the fragment. A
    // backslash ends it too, as browsers read it.
    const authority = rest.slice(2).split(/[/?#\\]/)[0] ?? "";
    const afterUser = authority.slice(authority.lastIndexOf("@") + 1);
    const host = decode(stripPort(afterUser).replace(WIDE_DOTS, ".")).toLowerCase().replace(/\.+$/, "");
    if (host === "") {
      return { name: address, kind: "site" };
    }
    return { name: registered(host), kind: "site" };
  }
  return { name: address, kind: "site" };
}

/// `host` without its port; an IPv6 address keeps its brackets.
function stripPort(host: string): string {
  if (host.startsWith("[")) {
    const end = host.indexOf("]");
    return end < 0 ? host : host.slice(0, end + 1);
  }
  const colon = host.indexOf(":");
  return colon < 0 ? host : host.slice(0, colon);
}

/// The name registered of `host`: its last two labels, three under a
/// country's second level (`exemple.co.uk`), the whole of an address by
/// number.
function registered(host: string): string {
  if (host.startsWith("[") || /^[0-9.]+$/.test(host) || /^0x/.test(host)) {
    return host;
  }
  const labels = host.split(".").filter((label) => label !== "");
  if (labels.length <= 2) {
    return labels.join(".");
  }
  const top = labels[labels.length - 1] ?? "";
  const second = labels[labels.length - 2] ?? "";
  const keep = top.length === 2 && SECOND_LEVEL.has(second) ? 3 : 2;
  return labels.slice(-keep).join(".");
}

/// The dots of other scripts as UTF-8 escapes: U+3002, U+FF0E, U+FF61,
/// which browsers read as dots in a host (UTS 46).
const WIDE_DOTS = /%E3%80%82|%EF%BC%8E|%EF%BD%A1/gi;

/// `text` with its escapes of visible ASCII read; any other escape stays as
/// it is, and so does any character that is not visible ASCII, escaped. The
/// core gives addresses in visible ASCII only (session v0.6.0-A2): what a
/// name in another script, or a character of direction, becomes is a
/// visible `%XX`.
function decode(text: string): string {
  const read = text.replace(/%([0-9a-fA-F]{2})/g, (escape, hex: string) => {
    const code = parseInt(hex, 16);
    return code > 0x20 && code < 0x7f ? String.fromCharCode(code) : escape;
  });
  return read.replace(/[^\x21-\x7e]/gu, (c) => escapeChar(c));
}

/// `c` as the `%XX` escapes of its UTF-8 bytes.
function escapeChar(c: string): string {
  const code = c.codePointAt(0) ?? 0;
  const bytes =
    code < 0x80
      ? [code]
      : code < 0x800
        ? [0xc0 | (code >> 6), 0x80 | (code & 0x3f)]
        : code < 0x10000
          ? [0xe0 | (code >> 12), 0x80 | ((code >> 6) & 0x3f), 0x80 | (code & 0x3f)]
          : [0xf0 | (code >> 18), 0x80 | ((code >> 12) & 0x3f), 0x80 | ((code >> 6) & 0x3f), 0x80 | (code & 0x3f)];
  return bytes.map((b) => `%${b.toString(16).toUpperCase().padStart(2, "0")}`).join("");
}

/// Left margin of a bookmark at `level`, in pixels: deeper levels stop
/// moving right past the twelfth, so that a title stays readable in a
/// narrow panel however deep the outline goes (64 levels at most).
export function indent(level: number): number {
  return Math.min(Math.max(level, 0), 12) * 14;
}

/// How far, in CSS pixels, a press may move and still be a click: a link
/// pressed and dragged moves the page instead of being followed.
export const CLICK_SLOP = 4;

/// Whether a press that moved by (`dx`, `dy`) stayed put, and is a click.
export function stayedPut(dx: number, dy: number): boolean {
  return Math.hypot(dx, dy) <= CLICK_SLOP;
}
