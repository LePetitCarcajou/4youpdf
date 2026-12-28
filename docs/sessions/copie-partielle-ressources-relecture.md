# Relecture copie-partielle-ressources

**Vérifié pendant cette relecture**
- Verts : `cargo test -p fyp-core` (`--lib` : 146 ; `partial` : 45 ; `partial_resources` : 31 ; `ops` : 17 ; `corpus`, `document`, `encryption`, `navigation`, `signature`), `cargo test -p fyp-cli -p fyp-host`, `cargo clippy -p fyp-core -p fyp-cli --all-targets -- -D warnings`, `cargo fmt --check` sur ces deux crates, compilation `wasm32-wasip1`.
- `Cargo.lock` est inchangé. Rien n'a changé dans `app/`, donc je n'ai pas lancé `build_ui.py`.
- L'arbre de travail est identique avant et après (sha256 des fichiers modifiés et non suivis).

**Non relancé** : `roundtrip.rs`, `cargo test -p fyp-app`, la cible de fuzz, les sondes du testeur (elles écrivent sur le disque).

**Corrections du second tour, relues dans le code** (`resources.rs` = `/home/user/4youpdf/crates/fyp-core/src/ops/partial/resources.rs`)

| Défaut | Correction | Test |
|---|---|---|
| N1 | `answer`, `request.asked_by != at` | oui |
| N2 | `is_list` | oui |
| N3 | catégorie vide écrite | oui |
| N4 | `content.rs`, `inline_image` | oui |
| N5 | `shown_on` | oui |
| N6 | mis au backlog | sans objet |

Les mutants survivants M13, N6, N7 et N15 ont chacun un test qui semble les viser. Je l'ai jugé à la lecture, sans rejouer les mutants.

**Questions du brief**
- La copie complète ne passe pas par `reduce` (appelé par `prune`, sous `if partial`).
- Les listes partagées de la source ne sont pas modifiées.
- Je n'ai vu ni panique possible, ni récursion entre objets, ni dépendance nouvelle.

## Bloquant

Rien.

## À corriger

1. **Le repli sur limite peut rester muet** (`resources.rs`, `reduce`, branche `Err(Error::LimitExceeded)`, et `has_resources`).
   - Seules les pages dont le `/Resources` n'est pas vide sont nommées. Une page sans liste (ou `<< >>`), dont une annotation, un champ ou le `/DR` du formulaire porte la liste commune, garde tout sans avertissement.
   - C'est le silence de N5, par l'autre chemin. Il contredit la décision 4, l'en-tête du fichier (« every page is reported ») et `docs/architecture.md` (« toutes les pages sont nommées »).
   - Correction : rendre `(0..pages.len())`.
   - Test à ajouter : limite atteinte, page à `/Resources << >>`, widget à `/DR 5 0 R`, `unread == [(0, 0)]`. `a_content_past_the_limits_keeps_everything` ne couvre que des pages qui ont une liste.
   - Constaté à la lecture, sans fichier de reproduction.

2. **Un découpage peut perdre l'avertissement** (`crates/fyp-cli/src/main.rs`, découpage, `match &parts.left`, branche `None`).
   - Si `left_by_parts` bute sur une limite, `fyp` dit seulement que « ce que les parties ne reprennent pas […] n'a pas pu être compté ». Il ne dit pas que des pages ont peut-être gardé les ressources d'autres pages.
   - Ajouter une ligne « attention » dans cette branche.

3. **Un opérateur collé au suivant fait retirer un nom sans doute annoncé** (`crates/fyp-core/src/content.rs`, `operator`, branche `_ => None`).
   - `/X DoQ` est lu comme un opérateur inconnu : `/X` est retiré et `certain` reste `true`.
   - De mémoire, pdf.js coupe un mot après un opérateur connu et dessine `/X` ; PDFium non. L'en-tête du module promet pourtant qu'un nom compte dès qu'un opérateur « may read it ».
   - Correction prudente : dire « non certain » quand un mot inconnu suit un nom et commence par un opérateur du tableau.
   - Test : `/X DoQ` et `/G gsq` dans `what_cannot_be_followed_is_said`. Mineur, fichier abîmé.

4. **Entrée de backlog restée ouverte** (`docs/backlog-technique.md`, vers la ligne 1387, « `fyp` se tait quand des ressources partagées restent »). La session la solde (`unread_line`), et elle renvoie à l'entrée qui vient d'être fermée. La fermer, datée, une fois les points 1 et 2 corrigés.

5. **`SECURITY.md` et `CHANGELOG.md` promettent un peu trop.** Ils n'annoncent qu'une exception, la page illisible. Il manque :
   - la limite de taille atteinte, où toutes les pages gardent tout ;
   - les formulaires nommés sans être dessinés (`/StmOwn`, `/OBJR`, `/Alternates`, `/PieceInfo`), qui restent « et rien ne le dit » selon la nouvelle entrée du backlog.

   Une phrase dans `SECURITY.md` suffit, sans détail de structure.

6. **`docs/architecture.md`, « Copie partielle », décrit la recherche d'avant N1.**
   - Le texte dit qu'un nom absent « est cherché dans celle de ce qui le dessine ». Le code le cherche dans toutes les listes au-dessus, et garde les homonymes trouvés à plusieurs niveaux.
   - Conséquence à écrire : un homonyme qui appartient à une page laissée peut rester, sans avertissement.

7. **Références à la norme.**
   - `crates/fyp-core/src/ops/partial.rs`, en-tête : la ligne ajoutée cite « 7.8.3 » nu, au lieu de `ISO 32000-2, 7.8.3`.
   - `resources.rs`, commentaire de `answer` : « ISO 32000-2, 8.10.1 » pour les vieux formulaires sans `/Resources`. De mémoire, c'est 7.8.3 ; à vérifier dans la norme.

8. **À écrire dans le rapport de fin, car rien dans le dépôt ne le montre.**
   - La validation des décisions par Martin : le brief demandait un arrêt en phase 1 et ne les donne que comme « proposées ».
   - La mesure de phase 1, exigée par le critère de fin : combien de fichiers partagent une réserve, combien ont un contenu non décodable. Seul le chiffre « aucun des 355 fichiers » figure au backlog, et je n'ai pas pu le vérifier.
   - `docs/feuille-de-route.md` renvoie déjà à ce rapport, qui n'existe pas encore.

9. **Le rendu n'a pas été comparé après les corrections de N1 à N5.** Le testeur les a trouvés avant ces corrections. Relancer `s13.py`, `s15.py`, `s16.py` et la comparaison du corpus sur le binaire actuel avant le commit. L'essai à « 0 différence sur 1 489 » portait sur une copie qui remonte toujours, pas sur le code retenu.

## Pour le backlog

- `docs/backlog-technique.md` :
  « - [ ] **`fyp` dit qu'une page « garde toutes les ressources » quand seul un champ les garde** (consigné le 28 décembre 2026, session copie-partielle-ressources, relecteur). Un `/DA` abîmé ou une apparence illisible laisse entier le `/DR` du champ : la page est nommée alors que sa propre liste a été réduite. Si c'est le `/DA` d'`/AcroForm` qui est abîmé, toutes les pages sont nommées, même quand aucun champ n'est gardé. L'avertissement est trop large, jamais trop étroit. »
- `docs/backlog-technique.md`, à ajouter à l'entrée « Copie partielle : ce que la réduction des ressources ne suit pas » :
  « Un nom qu'un formulaire imbriqué ne trouve pas dans sa liste est gardé dans toutes les listes au-dessus : un homonyme d'une page laissée peut rester, sans avertissement (28 décembre 2026, relecteur). »
- `docs/backlog-technique.md`, à ajouter à l'entrée « `Leftovers` n'est pas `#[non_exhaustive]` » :
  « La session copie-partielle-ressources y a ajouté `resources` et `unread` (28 décembre 2026) : changement cassant pour qui construit la structure. »

## Verdict

Aucun point bloquant : le travail tient le cœur du brief, et peut être committé une fois corrigés les deux silences (points 1 et 2), l'opérateur collé (point 3) et la documentation (points 4 à 7), puis la comparaison de rendu rejouée sur le code final (point 9).
