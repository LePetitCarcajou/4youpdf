// Where a bookmark or a link leads in the order on screen, and the site a
// web address leads to, set apart before anyone opens it.

import { CLICK_SLOP, describe, follow, indent, siteOf, stayedPut } from "../src/navigation.js";
import { equal, run, test } from "./check.js";

test("a page is found in the order on screen, wherever it went", () => {
  const order = [2, 0, 1];
  equal(follow({ kind: "page", page: 0 }, order), { kind: "go", position: 1 }, "moved");
  equal(follow({ kind: "page", page: 2 }, order), { kind: "go", position: 0 }, "first");
  equal(follow({ kind: "page", page: 3 }, order), { kind: "deleted", page: 4 }, "not in the order");
  equal(follow({ kind: "page", page: 1 }, [0, 2]), { kind: "deleted", page: 2 }, "deleted");
  equal(describe({ kind: "page", page: 0 }, order), "Aller à la page 2", "said");
});

test("a target not followed keeps its reason", () => {
  const reason = "l'action /Launch n'est pas suivie par 4YouPDF";
  equal(follow({ kind: "unsupported", reason }, [0]), { kind: "unsupported", reason }, "kept");
  equal(describe({ kind: "unsupported", reason }, [0]), `Non suivi : ${reason}`, "said");
});

test("the site shown is the name registered, not what is put in front", () => {
  const cases: [string, string][] = [
    ["https://exemple.fr/", "exemple.fr"],
    ["https://exemple.fr.autre-site.com/connexion", "autre-site.com"],
    ["https://www.impots.gouv.fr/accueil", "impots.gouv.fr"],
    ["https://banque.co.uk.piege.net/", "piege.net"],
    ["https://www.exemple.co.uk/", "exemple.co.uk"],
    ["HTTPS://WWW.Exemple.FR/", "exemple.fr"],
    ["https://exemple.fr./", "exemple.fr"],
    ["https://exemple.fr:8443/x", "exemple.fr"],
    ["https://exemple.fr?q=a.b.c", "exemple.fr"],
    ["https://exemple.fr#frag.ment", "exemple.fr"],
    ["https://exemple.fr\\@piege.net/", "exemple.fr"],
    ["https://localhost/", "localhost"],
  ];
  for (const [address, site] of cases) {
    equal(siteOf(address), { name: site, kind: "site" }, address);
  }
});

test("a user name before @ does not pass for the site", () => {
  equal(siteOf("https://banque.fr@piege.net/"), { name: "piege.net", kind: "site" }, "user");
  equal(siteOf("https://banque.fr:motdepasse@piege.net/"), { name: "piege.net", kind: "site" }, "user and password");
  equal(siteOf("https://a@b@piege.net/"), { name: "piege.net", kind: "site" }, "two @");
});

test("escapes are read, numbers and Punycode shown as they are", () => {
  equal(siteOf("https://exemple%2Efr.piege%2Enet/"), { name: "piege.net", kind: "site" }, "escaped dots");
  equal(siteOf("http://192.168.0.1/admin"), { name: "192.168.0.1", kind: "site" }, "IPv4");
  equal(siteOf("http://[::1]:8080/"), { name: "[::1]", kind: "site" }, "IPv6");
  equal(siteOf("http://0x7f000001/"), { name: "0x7f000001", kind: "site" }, "number in hex");
  equal(siteOf("https://xn--bnque-6qa.fr/"), { name: "xn--bnque-6qa.fr", kind: "site" }, "Punycode");
  equal(siteOf("https://exemple.fr/%E9"), { name: "exemple.fr", kind: "site" }, "bad escape in the path");
  equal(siteOf("https://%ZZ/"), { name: "%zz", kind: "site" }, "bad escape in the host");
});

test("a mail address is shown for mailto", () => {
  equal(siteOf("mailto:Contact@Exemple.fr?subject=x"), { name: "contact@exemple.fr", kind: "mail" }, "query");
  equal(siteOf("mailto:a@exemple.fr,b@piege.net"), { name: "a@exemple.fr", kind: "mail" }, "first of two");
  equal(siteOf("mailto:a%40exemple.fr"), { name: "a@exemple.fr", kind: "mail" }, "escaped");
  equal(describe({ kind: "web", address: "mailto:a@exemple.fr" }, []), "Écrire à a@exemple.fr", "said");
  equal(describe({ kind: "web", address: "https://x.exemple.fr/" }, []), "Lien vers exemple.fr", "a site said");
});

test("a host escaped in another script never shows as a look-alike", () => {
  const ascii = (name: string) => /^[\x21-\x7e]*$/.test(name);
  const cyrillic = siteOf("https://%D0%B0pple.com/login").name;
  equal(cyrillic, "%d0%b0pple.com", "the escape stays");
  equal(ascii(cyrillic), true, "ASCII only");
  equal(siteOf("https://banque.fr%E3%80%82evil%E3%80%82com/"), { name: "evil.com", kind: "site" }, "ideographic dots");
  equal(siteOf("https://banque.fr%EF%BC%8Eevil%EF%BD%A1com/"), { name: "evil.com", kind: "site" }, "full-width dots");
  equal(siteOf("https://аpple.com/").name, "%D0%B0pple.com".toLowerCase(), "raw, escaped");
  equal(ascii(siteOf("mailto:%D0%B0dmin@banque.fr").name), true, "mail");
});

test("a site never carries a direction or an invisible character", () => {
  const hidden = /[\u200b-\u200f\u202a-\u202e\u2066-\u2069\u00ad]/;
  for (const address of [
    "mailto:%E2%80%AErf.euqnab@live.com",
    "mailto:%E2%80%AEx@y.fr",
    "https://%E2%80%AEa.fr/",
    "https://a%E2%80%8B.fr/",
    "https://a%C2%ADb.fr/",
    "mailto:a\u202eb@c.fr",
  ]) {
    const name = siteOf(address).name;
    equal(hidden.test(name), false, address);
  }
  equal(siteOf("mailto:%E2%80%AErf.euqnab@live.com").name, "%e2%80%aerf.euqnab@live.com", "shown escaped");
  equal(siteOf("mailto:a%20b@c.fr").name, "a%20b@c.fr", "a space stays escaped");
});

test("an address without a host is shown whole", () => {
  equal(siteOf("https:///chemin"), { name: "https:///chemin", kind: "site" }, "empty host");
  equal(siteOf("ftp://exemple.fr/"), { name: "ftp://exemple.fr/", kind: "site" }, "another scheme");
});

test("a press that moves is a drag, not a click on a link", () => {
  equal(stayedPut(0, 0), true, "still");
  equal(stayedPut(3, -2), true, "a tremor");
  equal(stayedPut(CLICK_SLOP, 0), true, "at the edge");
  equal(stayedPut(CLICK_SLOP + 1, 0), false, "past it");
  equal(stayedPut(-150, -150), false, "a drag");
});

test("deep bookmarks stop moving right", () => {
  equal(indent(0), 0, "top");
  equal(indent(1), 14, "child");
  equal(indent(12), 168, "twelfth");
  equal(indent(64), 168, "deepest");
  equal(indent(-1), 0, "never negative");
});

void run();
