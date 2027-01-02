# Tests de la session lecture-des-pages

**Résumé.** Environ 65 exécutions d'attaque, plus 252 comparaisons avant/après. Un défaut **bloquant** : un PDF de 534 octets occupe encore `fyp links` 9 s, et un de 557 octets plus de 40 s (arrêté). Même cause pour `fyp outline`. Trois remarques mineures. Aucun document sain refusé à tort, aucune limite avalée en silence.
**Je n'ai lancé ni `cargo`, ni la fenêtre, ni une épreuve des tests par code cassé** (voir la partie 4).

## 1. Vérifications de base

| Commande | Résultat |
|---|---|
| `cargo test`, `clippy`, `wasm32-wasip1` | **Non lancés** |
| `links`, `outline`, `info` sur `tests/fixtures/*.pdf` sauf `pages-long-to-read.pdf`, sans mot de passe et avec `owner` ; `new.exe` contre `v0.6.3-before.exe` | 252 comparaisons (sortie et code de retour), 0 différence |
| `links` et `outline` sur tous les fichiers de `atk/` et les deux nouvelles fixtures | 0,6 s au plus |
| `fyp links` sur `isartor-6-1-12-t01-fail-a.pdf` (10 000 pages) | 0,1 s, « aucun lien » |
| `git status --short` avant et après | Identique, 25 lignes |
| `Cargo.lock` | Inchangé |

## 2. Cas essayés

Les PDF fabriqués sont restés en mémoire et ont été passés à `fyp` par un tube nommé Windows : il n'y a donc **aucun script sous `target/agents/lecture/testeur/`**. Pour les écritures, la sortie visait un dossier absent : tout le calcul a lieu et seule l'écriture finale échoue. « Aboutit » veut dire que cette dernière étape est atteinte.

| Cas | Taille | Attendu | Obtenu | Verdict |
|---|---:|---|---|---|
| `links`, 20 liens vers une destination nommée géante | 532 o | ≤ 3 s | 1,2 s (avant : 1,2 s) | passe |
| **Idem, 200 liens sur une page** | 534 o | ≤ 3 s | **9,2 s** (avant : 10,0 s) | **défaut D1** |
| **Idem, 20 000 liens** | 557 o | ≤ 3 s | **> 40 s, arrêté** | **défaut D1** |
| **Idem, 200 pages d'un lien chacune** | 2,5 Ko | ≤ 3 s | **10,3 s** | **défaut D1** |
| **Idem, par l'arbre `/Names /Dests`**, tableau deux fois plus court, 200 liens | 545 o | ≤ 3 s | **5,2 s** | **défaut D1** |
| **`outline`, 3 000 signets vers cette destination** | 19,7 Ko | ≤ 3 s | **> 40 s, arrêté** | **défaut D1** |
| Destination qui est une chaîne de 7 Mio, 200 liens | 595 o | ≤ 3 s | 0,5 s | passe |
| Extraction et rotation du fichier de 200 pages | 2,5 Ko | ≤ 3 s | 0,7 s et 0,6 s | passe |
| `rewrite` : pages20000, broken5000, annotations5000 | 60 à 238 Ko | refus rapide | 0,1 s au plus, limite nommée | passe |
| `rewrite` : names2000, slow2000 (texte lent) | 25 Ko | ≤ 3 s | 1,9 s et 1,6 s, refus | passe |
| `pages extract` sur ces cinq fichiers | 25 à 238 Ko | ≤ 3 s | 0,1 à 1,0 s ; quatre refus par une limite, `broken5000` par une erreur de syntaxe | passe |
| 3 000 pages partageant un `/Annots` long (dictionnaires, références, tableaux) ; `links`, `extract`, `rotate`, `rewrite` | 20 Ko | ≤ 3 s | 0,4 à 1,2 s | passe |
| Table cassée, document reconstruit, 5 000 pages longues ; cinq commandes | 60 Ko | ≤ 3 s | 0,1 s au plus | passe |
| Fusion de 1, 20 et 60 fois un fichier à une page longue | 554 o chacun | proportionnel | 0,0 / 0,3 / 0,8 s, aboutit | passe |
| Extraction de 400 pages sur 500, contenu partagé très compressé | 4,8 Ko | ≤ 3 s | 0,0 s, comme avant | passe, mais peu probant : je n'ai pas vérifié que le contenu était décodé |
| Document sain, 200 000 et 400 000 éléments de structure variés ; `rewrite`, `rotate` | 6,3 et 12,6 Mo | accepté | aboutit, 0,9 à 3,9 s, mêmes durées qu'avant | passe |
| Document sain très répétitif, 200 000 à 400 000 éléments | 2,8 à 5,5 Mo | comme avant | mêmes issues qu'avant : `rewrite` aboutit ; `rotate` est refusé dès 300 000 par l'ancienne limite de **mémoire** | passe |

## 3. Défauts

### D1 — Une destination nommée géante est recopiée pour chaque lien ou signet, sans être comptée (bloquant)

**Gravité.** Le défaut existait avant, mais il contredit l'objectif du brief. Il contredit aussi `SECURITY.md` et `CHANGELOG.md` (« lu ou refusé en une ou deux secondes ») et `docs/charte.md`.

**Cause, lue dans le code.** `Targets::named` (`navigation.rs`) fait `.cloned()` sur la valeur trouvée dans `old_dests` ou dans l'arbre de noms. `readable` la recopie ensuite, car `Document::resolve` clone tout objet direct. Or `Reading` ne compte que le texte lu par `get` : une copie en mémoire ne coûte rien à la borne. Le budget mémoire ne la compte pas non plus. Le coût mesuré est d'environ 45 ms par lien pour 1,5 million d'éléments, et il est proportionnel au nombre de liens. J'en déduis environ un quart d'heure pour le fichier de 557 octets (non mesuré).

**Reproduction minimale.** Ces trois objets dans un object stream compressé deux fois par Flate :
```
1: << /Type /Catalog /Pages 2 0 R /Dests << /a [3 0 R /Fit 1 1 1 … (1 572 864 fois)] >> >>
2: << /Type /Pages /Kids [3 0 R] /Count 1 >>
3: << /Type /Page /MediaBox [0 0 9 9] /Annots [ << /Subtype /Link /Rect [0 0 1 1] /Dest /a >> ×200 ] >>
```
Puis `fyp links`. Pour les signets : 3 000 objets `<< /Title (t) /Dest /a /Next … >>` et `fyp outline`.

**Dans la fenêtre.** `page_links` et les signets appellent le même code, mais dans `spawn_blocking`. D'après le code, la fenêtre ne devrait pas se figer, mais un fil de calcul resterait occupé. Non essayé.

**Pistes.**
- Ne pas copier : résoudre par emprunt et ne garder que les premiers éléments utiles (page, vue, quatre nombres).
- Ou retenir la cible déjà calculée pour chaque nom.
- Ou compter `footprint()` de chaque valeur rendue, comme le fait déjà `Search::read` dans `signature.rs`. Dans ce cas, vérifier les documents sains aux nombreux liens.

**Tests à ajouter** dans `crates/fyp-core/tests/pages_budget.rs`, avec une fixture `dests-long-to-copy.pdf` (environ 550 octets) :
- `a_named_destination_is_not_copied_for_every_link` : `/Dests` et `/Names /Dests`, sur une page et sur 200 ; `LinkReader` rend les bons liens, ou une `LimitExceeded`.
- `a_named_destination_is_not_copied_for_every_bookmark` : de même pour `navigation::outline`.
- Préférer un compteur à une durée ; à défaut, 20 000 liens et un délai large.

### D2 — Commentaire de test au mauvais endroit (à corriger, mineur)

`app/src/links.rs`, lignes 586-589 : le commentaire de `a_link_lies_where_pdfium_turns_an_odd_rotation` (« `rotate-odd.pdf` : the same link… ») est maintenant collé au-dessus de `a_box_long_to_read_is_refused`. Le test d'origine n'en a plus. Aucun test à ajouter.

### D3 — Un test existant a été allégé (à signaler dans le rapport)

`decoded_object_streams_stay_under_the_retained_cap` passe de 8 × 4 Mio à 8 × 3 Mio, et son plafond de 10 à 8 Mio. L'ancien cas (32 Mio de texte, plus le décodage) dépasserait sans doute la nouvelle borne. Ce n'est pas un document réaliste, mais c'est bien une entrée autrefois lue et désormais refusée.

### D4 — La borne d'une fusion est par document (backlog)

60 fichiers prennent 0,8 s, donc rien de grave ici. `docs/architecture.md` le dit, mais pas `SECURITY.md`, qui ne cite que le découpage.

### Limite avalée en silence : rien trouvé

À la lecture, `readable`, `entry`, `unless_limit`, `tolerant`, `drain` et `Writer::write` rendent tous `LimitExceeded`. `Reading::get` contrôle avant et après chaque lecture : passer outre l'erreur ne relance rien. `is_signed` garde son repli documenté.

## 4. Ce que je n'ai pas pu vérifier

Mon cadre d'exécution m'interdit de créer le moindre fichier, même sous `target/`, malgré l'autorisation du brief.

- **`cargo test`, `clippy`, `wasm32-wasip1`** : non lancés, car ils écrivent dans `target/`. À faire par la session principale.
- **Les tests échouent-ils sans la correction ?** Non prouvé, faute de copie du dépôt à casser. À la lecture, `assert_over` exige la limite et le message exacts, ce que l'ancien code ne pouvait pas rendre. Aucun test ne couvre D1.
- **La fenêtre** (`hang.py`) : non lancée, car l'application écrit dans son profil. Le gel à l'ouverture n'est donc pas mesuré.
- **Contenu des copies produites** : non comparé, puisque rien n'a été écrit. Seuls l'issue et le temps le sont.
- **Corpus complet** : je n'ai pas refait la comparaison en cours. J'ai seulement lu `cmp-low.txt` : 4 572 fichiers et 4 différences, sur la fixture piégée et sur le fichier Isartor qui dépassait le délai avant.
- **Fichier chiffré et piégé à la fois**, **découpage**, **gros fichier piégé de plusieurs Mio** : non essayés.
