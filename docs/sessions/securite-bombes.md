# Session securite-bombes — Un PDF ne fait plus avorter le noyau faute de mémoire

**Type** : correctif de sécurité hors série, issu de l'audit du 23 décembre
2026 (commit `538620d`) · **Lancement** : `/session securite-bombes` ·
**Arrêt en phase 1** : non, les décisions sont datées · **Crates autorisés** : `fyp-core`. Pas de
dépendance nouvelle. `Cargo.lock` : la seule mise à jour de la décision 6.
La session ne touche pas `app/` : elle peut tourner dans le cloud.

> Brief rédigé par l'audit. Martin a validé les décisions ci-dessous telles
> quelles le 24 décembre 2026.

## À lire d'abord

- `SECURITY.md`, « Ce que le projet garantit » : « un PDF malformé peut
  échouer, jamais planter ». Les deux défauts ci-dessous le démentent.
- `crates/fyp-core/src/xref.rs` : `parse_stream_section`, `index_pairs`,
  `decode_row`, `Xref::parse_with_limits` (la fusion des sections par
  `/Prev`), et les usages de `XrefEntry::Free` (`writer.rs` les relit, et
  une entrée libre récente masque un objet d'une section plus ancienne).
- `crates/fyp-core/src/document.rs` : `object_stream`, `cache`,
  `load_object_stream`, `get_compressed`.
- `crates/fyp-core/src/filters.rs` : `DecodeLimits`, `decode_stream_with`,
  `filter_chain`.
- `crates/fyp-core/src/recover.rs` : `Scan::load_object_stream`.
- `docs/backlog-technique.md` : « Les object streams d'un fichier
  reconstruit sont tous décodés à l'ouverture, sans débit du budget du
  scan », qui annonce déjà le plafond global de décodage par document.
- L'annexe de ce brief : le générateur des fichiers de reproduction.

## Ce que l'audit a mesuré

`fyp` en build release, Linux, mémoire plafonnée à 5,5 Gio.

| Fichier | Taille | Commande | Durée | Mémoire | Fin |
|---|---|---|---|---|---|
| flux xref, 16 Mio décodés | 16 Ko | `fyp info` | 3,5 s | 712 Mio | ouvert après reconstruction |
| flux xref, 64 Mio décodés | 65 Ko | `fyp info` | 11,1 s | 2,8 Gio | ouvert après reconstruction |
| flux xref, 250 Mio décodés | 255 Ko | `fyp info` | 22,3 s | plus de 5,5 Gio | avorté, `memory allocation failed` |
| 8 flux d'objets de 200 Mio | 1,6 Mo | `fyp rewrite` | 2,5 s | 1,8 Gio | écrit |
| 40 flux d'objets de 200 Mio | 8 Mo | `fyp rewrite` | 7,0 s | plus de 4,8 Gio | avorté |

- **Flux xref.** Avec `/W [1 0 0]`, chaque octet décodé est une ligne, et
  chaque ligne de type 0 devient une entrée `Free` du `BTreeMap` : environ
  44 octets de mémoire par octet décodé, sous la seule limite de 256 Mio
  de `DecodeLimits::max_output`.
- **Flux d'objets.** `Document::object_stream` garde chaque flux décodé
  dans un cache jamais vidé : une arborescence de pages répartie sur N
  flux de 200 Mio retient N × 200 Mio. L'application la parcourt dès
  l'ouverture (`session::describe` appelle `page_infos`). Un chargement
  qui échoue n'est pas mémorisé : il est décodé de nouveau à chaque objet
  demandé (non mesuré).

## Objectif

Ouvrir, décrire, réécrire ou fusionner un PDF ne demande jamais plus de
mémoire qu'un multiple borné de sa taille, plus une constante : un fichier
qui dépasse échoue par un `fyp_core::Error` qui nomme la limite, ou est
lu dans la borne. Les deux familles de fichiers de l'audit ont leur test,
et aucun fichier du corpus aujourd'hui lu ne cesse de l'être.

## Décisions déjà prises (validées par Martin le 24 décembre 2026)

1. **La table d'un flux xref est bornée.** La mémoire que
   `parse_stream_section` engage ne dépend plus des seuls octets décodés :
   elle est bornée par la taille du fichier, à un facteur près que la
   session fixe et justifie. Les sections reliées par `/Prev` et
   `/XRefStm` partagent la même borne : dix sections ne valent pas dix
   fois le plafond.
2. **Les entrées libres ne sont pas ignorées.** Une entrée libre d'une
   section récente continue de masquer l'objet d'une section plus
   ancienne, et le writer continue de les relire. Les stocker autrement
   (par plages) est permis ; changer ce qu'un fichier sain donne ne l'est
   pas.
3. **Un plafond global de décodage par document** rejoint `DecodeLimits`,
   à côté de `max_output` : la somme des octets décodés que le document
   retient à un instant donné ne le dépasse pas. Le cache des flux
   d'objets devient borné en octets et évince le flux le plus anciennement
   utilisé ; un flux qui ne tient pas seul dans le plafond est une erreur
   qui nomme la limite.
4. **Un chargement de flux d'objets qui échoue est mémorisé** : le même
   flux n'est pas décodé une seconde fois pour l'objet suivant.
5. **Aucun fichier aujourd'hui lu ne cesse de l'être, et le corpus le
   prouve**, comme à la session v0.5.1-recover : `python
   tools/fetch_corpus.py`, puis `cargo test -p fyp-core --test corpus
   --release` avant et après, chaque rapport écrit à part
   (`FYP_CORPUS_REPORT`), mêmes chiffres cause par cause. Les deux résumés
   figurent dans le rapport.
6. **`wasmtime` passe à 48.0.12** (`cargo update -p wasmtime --precise
   48.0.12`, rien d'autre dans `Cargo.lock`) : `cargo audit` rattache à
   48.0.11 les avis RUSTSEC-2026-0691, 0692 et 0693 du 17 décembre 2026.
   La session lit les trois avis, dit dans son rapport si `fyp-host` y est
   exposé avec les fonctions qu'il active, et `cargo deny check` passe.
7. **Le test borne du travail, pas du temps ni la mémoire de la machine** :
   comme `hostile_megabytes_fail_fast`, il compte (entrées de table
   créées, octets décodés retenus) et ne dépend pas de la machine.
8. **`SECURITY.md` dit vrai à la fin** : la phrase « jamais planter »
   reste si elle est tenue pour la mémoire aussi, et ce qui ne l'est pas
   encore est nommé dans `docs/backlog-technique.md`.
9. **Les autres constats de l'audit vont au backlog**, datés du 23
   décembre 2026, sans correctif ici (section « Lignes de backlog »).

## Questions laissées à la session

- Le mécanisme de la décision 1 : plafonner le nombre de lignes lues,
  stocker les entrées libres par plages, donner au flux xref un plafond
  de décodage propre, ou une combinaison. Un plafond sur le nombre de
  lignes doit tenir compte des objets rangés dans des flux d'objets
  compressés, qui coûtent bien moins d'un octet de fichier chacun : le
  corpus tranche.
- La valeur par défaut du plafond global de la décision 3, justifiée par
  le plus gros besoin constaté sur le corpus.
- Fermer ou réduire l'entrée de backlog sur les object streams d'un
  fichier reconstruit, selon que le plafond global couvre ou non
  `recover::Scan::load_object_stream`.

## Hors périmètre

- `app/`, `fyp-host`, `fyp-cli`, `fyp-plugin-api` : aucun changement de
  code. Si le plafond global demande un réglage côté application, c'est
  une ligne de backlog.
- La lecture par blocs et le « Palier mémoire » de la feuille de route.
- Les constats 4 à 7 de l'audit (ci-dessous) : backlog seulement.

## Lignes de backlog (décision 9)

À ajouter à `docs/backlog-technique.md` après avoir vérifié qu'elles n'y
sont pas déjà, chacune « consigné le 23 décembre 2026, audit de sécurité » :

- **Les commandes de la fenêtre acceptent n'importe quel chemin venu de la
  page.** `open_document`, `merge_documents`, `save_document` (qui écrit
  avec `replace = true`) et `split_document` prennent un chemin en texte.
  La CSP rend une injection de script très improbable ; si elle arrivait,
  la page ouvrirait tout PDF lisible et remplacerait tout fichier
  inscriptible. Remède : les commandes `pick_*` rendent un jeton, Rust
  garde la table jeton → chemin, fichiers déposés et fichier de la ligne
  de commande compris.
- **Le mot de passe passe par `--password` et reste en clair en mémoire.**
  `fyp … --password` le laisse dans l'historique du shell et la liste des
  processus : le lire sur l'entrée standard ou par une invite.
  `Session::password` est une `String` copiée à chaque rendu, jamais
  effacée (`zeroize` serait une dépendance nouvelle).
- **L'installeur et l'exécutable Windows ne sont pas signés
  (Authenticode).** Sommes SHA-256 et attestation de provenance existent,
  mais SmartScreen avertit et rien ne distingue l'installeur d'une copie
  modifiée sans `gh attestation verify`.
- **La chaîne de filtres d'un flux n'a pas de longueur maximale.**
  `filter_chain` accepte un nombre quelconque d'étages, chacun autorisé à
  256 Mio. Aucun fichier d'attaque construit ; un plafond d'une dizaine
  d'étages suffit.
- **`ci.yml` et `fuzz.yml` n'ont pas de bloc `permissions`** : leur jeton
  suit le réglage par défaut du dépôt. Fixer `contents: read`.
- **`fyp run` cherche les modules dans `./plugins` du dossier courant par
  défaut** : un dossier que l'utilisateur n'a pas forcément choisi.
- **Aucune cible de fuzz ne mesure la mémoire** : c'est pourquoi les deux
  bombes de cette session leur ont échappé.

## Critère de fin

- Un test par famille, qui aurait échoué avant le correctif : le flux xref
  de 16 Mio décodés et les flux d'objets, fabriqués dans le test
  (`fixtures_gen.rs`) plutôt que rangés en fichiers de plusieurs
  mégaoctets ; le plus petit, `xref-bomb-16.pdf` (16 Ko), peut être une
  fixture de `tests/fixtures/`. Le rapport cite le compte avant et après.
- `fyp info` sur le flux xref de 250 Mio décodés et `fyp rewrite` sur les
  40 flux d'objets finissent par une erreur qui nomme la limite, ou par
  une lecture dans la borne : jamais par un avortement.
- Le corpus donne les mêmes chiffres avant et après (décision 5).
- `cargo test -p fyp-core`, `cargo clippy -p fyp-core --all-targets -- -D
  warnings`, `cargo build -p fyp-core --target wasm32-wasip1` et `cargo
  deny check` au vert.
- `docs/architecture.md`, `SECURITY.md` et `docs/backlog-technique.md` à
  jour ; `CHANGELOG.md` selon l'usage du dépôt.

## Pour le testeur

- Les cinq fichiers de l'annexe, sous `target/agents/securite-bombes/`,
  avec la mémoire du processus plafonnée (`ulimit -v`, ou un Job sous
  Windows) : aucun ne doit avorter.
- Les variantes que le correctif pourrait manquer : `/W [0 1 0]`,
  `/W [1 1 1]` avec des lignes de type 1 à l'offset 0 (traitées comme
  libres) et de type 2 ; `/Index` à plages multiples ou qui se
  recouvrent ; dix sections chaînées par `/Prev`, chacune juste sous le
  plafond ; un fichier hybride (`/XRefStm`) ; le même flux xref atteint
  par la reconstruction (`recover.rs`).
- Pour le cache : des pages lues dans un ordre qui fait alterner deux
  flux (éviction puis rechargement à chaque page, donc un coût en temps à
  mesurer) ; un flux d'objets juste au-dessus du plafond global ; un flux
  qui échoue, référencé par 100 000 objets.
- Un fichier sain et gros du corpus, pour montrer que le plafond ne le
  ralentit ni ne le refuse.

## Pour le relecteur

- La décision 2 : qu'une entrée libre masque toujours un objet plus
  ancien, et que `writer.rs` donne les mêmes octets qu'avant sur les
  fixtures (`roundtrip.rs`).
- Que le test compte bien ce qu'il prétend borner, et qu'aucun compteur
  sous `#[cfg(test)]` ne change le comportement hors test.
- Que `fyp-core` compile toujours pour `wasm32-wasip1` et que le plafond
  global ne suppose pas un `usize` de 64 bits.
- Que rien hors `fyp-core` et `Cargo.lock` n'a changé.

## Après la session (Martin)

1. Relire la pull request, la fusionner en *squash*.
2. Décider du tag : un correctif de sécurité fait avancer la version du
   workspace (`docs/paliers.md`, « Nommage »).
3. Activer le signalement privé des vulnérabilités avant la première
   release publique, si ce n'est pas fait (entrée déjà au backlog).

## Annexe — générateur des fichiers de reproduction

`python gen_bombes_pdf.py <dossier existant>` écrit `xref-bomb-16.pdf`,
`xref-bomb-64.pdf`, `xref-bomb-250.pdf`, `objstm-bomb-8x200.pdf` et
`objstm-bomb-40x200.pdf`. Python 3, sans dépendance.

```python
import zlib, sys, os
out = sys.argv[1]
def w(name, b):
    open(os.path.join(out, name), 'wb').write(b)

def xref_bomb(mib, w1=(1,0,0), fill=b'\x00'):
    # classic body + xref stream whose rows inflate to `mib` MiB of free entries
    body = b"%PDF-1.7\n"
    objs = {}
    def add(n, s):
        nonlocal body
        objs[n] = len(body); body += b"%d 0 obj\n" % n + s + b"\nendobj\n"
    add(1, b"<< /Type /Catalog /Pages 2 0 R >>")
    add(2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>")
    add(3, b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>")
    co = zlib.compressobj(9)
    chunk = fill * (1 << 20)
    data = b"".join(co.compress(chunk) for _ in range(mib)) + co.flush()
    at = len(body)
    body += (b"4 0 obj\n<< /Type /XRef /Size 4000000000 /W [%d %d %d] /Root 1 0 R /Filter /FlateDecode /Length %d >>\nstream\n" % (*w1, len(data))) + data + b"\nendstream\nendobj\n"
    body += b"startxref\n%d\n%%%%EOF\n" % at
    return body

for mib in (16, 64, 250):
    w("xref-bomb-%d.pdf" % mib, xref_bomb(mib))

def objstm_bomb(n, mib):
    # n object streams, each inflating to `mib` MiB, each holding one page; all referenced by the page tree
    body = b"%PDF-1.7\n"
    off = {}
    def add(num, s):
        nonlocal body
        off[num] = len(body); body += b"%d 0 obj\n" % num + s + b"\nendobj\n"
    kids = b" ".join(b"%d 0 R" % (100 + i) for i in range(n))
    add(1, b"<< /Type /Catalog /Pages 2 0 R >>")
    add(2, b"<< /Type /Pages /Kids [" + kids + b"] /Count %d >>" % n)
    for i in range(n):
        num = 100 + i
        head = b"%d 0 " % num
        obj = b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>"
        plain = head + obj + b" " * ((mib << 20) - len(head) - len(obj))
        data = zlib.compress(plain, 9)
        add(1000 + i, b"<< /Type /ObjStm /N 1 /First %d /Filter /FlateDecode /Length %d >>\nstream\n" % (len(head), len(data)) + data + b"\nendstream")
    # xref stream
    rows = bytearray()
    size = 1000 + n + 1
    def row(t, a, b): 
        rows.extend(bytes([t]) + a.to_bytes(4, 'big') + b.to_bytes(2, 'big'))
    at = len(body)
    for num in range(size + 1):
        if num == size: row(1, at, 0)
        elif num in off: row(1, off[num], 0)
        elif 100 <= num < 100 + n: row(2, 1000 + (num - 100), 0)
        else: row(0, 0, 0)
    body += b"%d 0 obj\n<< /Type /XRef /Size %d /W [1 4 2] /Root 1 0 R /Length %d >>\nstream\n" % (size, size + 1, len(rows)) + bytes(rows) + b"\nendstream\nendobj\n"
    body += b"startxref\n%d\n%%%%EOF\n" % at
    return body

w("objstm-bomb-8x200.pdf", objstm_bomb(8, 200))
w("objstm-bomb-40x200.pdf", objstm_bomb(40, 200))
for f in sorted(os.listdir(out)):
    print(f, os.path.getsize(os.path.join(out, f)))
```
