# Relecture securite-bombes

**Vérifié par exécution**
- `cargo test -p fyp-core` : vert, 119 tests unitaires et tous les tests d'intégration.
- `clippy --all-targets -D warnings`, `cargo fmt -p fyp-core -- --check`, build `wasm32-wasip1` et `cargo deny check` : verts.
- Rapports de corpus avant et après (`target/agents/securite-bombes/corpus-*.md`) : ils ne diffèrent que par les durées et le tableau des fichiers les plus lents.
- Empreinte de l'arbre identique avant et après mon passage.

**Limite de cette relecture.** Je n'ai exécuté que `fyp info`, sur des PDF fabriqués en mémoire et passés par l'entrée standard. Les points marqués « lu » sont déduits du code, sans reproduction exécutée.

**Conforme au brief**
- Décision 2 : l'entrée libre masque toujours l'objet plus ancien (`a_free_entry_hides_the_object_of_an_older_section`), et `roundtrip.rs` est vert.
- Les compteurs `count_row` et `count_load` sont vides hors `#[cfg(test)]`.
- Les calculs de plafond saturent, donc ils ne supposent pas un `usize` de 64 bits.
- `fuzz/` change (trois fichiers, un champ chacun). C'est hors de la liste « rien hors `fyp-core` et `Cargo.lock` », mais imposé par le nouveau champ public de `DecodeLimits` : à dire dans le rapport.

## Bloquant

**B1. La correction de D1 est incomplète : un arbre de pages garde encore des gigaoctets sans les compter (lu).** `/home/user/4youpdf/crates/fyp-core/src/ops.rs`, `walk`, deux chemins :
- **Lignes 113 à 115.** Chaque élément de `/Kids` n'est débité que de la taille de `(Object, Rc<Dict>)`, sans son contenu. Un élément direct géant reste sur la pile pendant toute la descente.
- **Ligne 104.** Un attribut hérité (`/Resources`…) d'un nœud intermédiaire est cloné et retenu par la pile. Il n'est débité que s'il arrive dans une page.

Reproduction à construire, sur le modèle de `e-sh20.pdf` : 20 numéros (10 à 29) au même offset d'un object stream, avec l'un de ces deux corps :
- `<< /Kids [10 0 R … 29 0 R [0 0 0 …]] >>`
- `<< /Kids [10 0 R … 29 0 R] /Resources [0 0 0 …] >>`

Avec 7 Mi d'entiers, chaque niveau retient environ 350 Mio, soit près de 7 Gio à 20 niveaux pour une quinzaine de Ko.

- **Pourquoi c'est bloquant.** `session::page_infos` appelle `ops::pages` à l'ouverture (`app/src/session.rs`, 883). L'« Objectif » (« ouvrir, décrire ») n'est donc pas tenu, et `SECURITY.md` affirme le contraire.
- **Correction.** Débiter `Object::footprint` de chaque élément empilé et de chaque attribut hérité inséré.
- **Tests.** Un par chemin. `many_numbers_for_one_compressed_object_stop_at_the_expansion_cap` ne couvre que des pages feuilles.

## À corriger

1. **D4 n'est corrigé qu'en partie (exécuté).** `xref.rs`, 442 : `budget.spend(rows.len())` compte les lignes de la sortie finale, pas les octets décodés par les étages intermédiaires.
   - Avec `/Filter [/FlateDecode /FlateDecode /ASCIIHexDecode]`, 250 Mio décodés commençant par `>` donnent zéro ligne.
   - `fyp info` prend 2,6 s pour 20 sections (14 600 octets) et 7,7 s pour 60 sections (43 440 octets), donc un coût linéaire. Le même fichier sans le dernier filtre prend 0,2 s.
   - Le commentaire des lignes 440-441 (« a chain of sections that claim none must end too ») n'est donc pas tenu.
   - Débiter un coût par section décodée, ou coller la première ligne de backlog ci-dessous. Dans les deux cas, ne pas écrire « D4 corrigé » sans réserve dans le rapport.

2. **Reste de D2 : une erreur de syntaxe passe encore pour une limite (lu).** `document.rs`, 552 à 570.
   - Un tableau non fermé (`[1 2`) suivi de petits objets, dans un flux de plus de 16 Mio, est lu jusqu'à la coupe et donne `UnexpectedEof`. La relecture bornée à l'objet suivant échoue aussi, et `.ok()` jette cette erreur : le résultat est `LimitExceeded`, donc toute la réécriture est refusée. Avant la session, l'objet cassé était laissé de côté.
   - Quand un objet suivant commence avant la coupe, l'objet tient dans les 16 Mio : rendre l'erreur de cette relecture (`BadObjectStream`).
   - `a_syntax_error_in_a_large_object_stream_is_not_a_limit` ne teste que `<< /A [1 2 >>`, qui échoue tout de suite. Y ajouter `[1 2`.

3. **`SECURITY.md`, 27 à 31 : « Deux chemins n'ont pas encore de plafond » est inexact (lu).** Il en manque au moins deux dans `navigation.rs` :
   - **Titres de signets** (210 à 215) : `/Title 50 0 R` est relu et gardé pour chaque signet, jusqu'à 100 000 signets. Une seule chaîne compressée de 16 Mio partagée par quelques centaines de signets suffit.
   - **Valeurs de l'arbre des destinations nommées** (592) : le nombre d'entrées est plafonné, pas leur taille.

   Nommer ces chemins, ou écrire que la lecture des signets et des liens n'a pas de plafond. L'application n'appelle pas encore `navigation` ; `fyp outline` et `fyp links` y sont exposés.

4. **`docs/architecture.md`, 143 à 145, est faux pour `ops::split` (lu).** Le texte dit que ce qu'une opération garde ou écrit ne dépasse pas le plafond. Or `split` (`ops.rs`, 300) accumule toutes les parties en mémoire, chacune avec un budget neuf. Préciser « par partie » et ajouter la ligne de backlog ci-dessous.

5. **`docs/backlog-technique.md`, 486 à 491 : une exposition encore réelle a été retirée.** L'ancienne entrée disait que le chemin normal « reste exposé à une arborescence de pages répartie sur des milliers de flux ». La mémoire est maintenant bornée, mais pas le temps : `RELOAD_FACTOR` ne limite que les relectures, pas les premiers décodages. Remettre cette phrase, limitée à la durée.

6. **« Une constante de l'ordre du gigaoctet » (`SECURITY.md`, 26) n'est pas vérifiée, et paraît optimiste pour une fusion.** Un document peut additionner :
   - 512 Mio de cache ;
   - jusqu'à 256 Mio chacun pour les pages, leur clone, la sortie et l'instantané de `clean_dead_destinations` ;
   - le fichier écrit.

   Mesurer le pic, ou écrire « quelques gigaoctets ».

7. **À ne pas oublier dans le rapport, qui n'existe pas encore :**
   - l'exposition de `fyp-host` à RUSTSEC-2026-0691, 0692 et 0693 (décision 6), que le testeur n'a pas analysée non plus ;
   - les deux résumés du corpus (décision 5) ;
   - les comptes avant et après des deux tests ;
   - D6, une réécriture désormais refusée, comme changement de comportement ;
   - les lignes `windows-sys` de `Cargo.lock`, que le testeur a reproduites avec la seule commande autorisée ;
   - l'absence d'entrée dans `CHANGELOG.md`, conforme à l'usage du dépôt (une section par version, écrite à la release).

## Pour le backlog

Toutes visent `docs/backlog-technique.md`. J'y ai cherché des doublons sans en trouver.

- [ ] **Une chaîne `/Prev` dont les sections décodent beaucoup et ne rendent aucune ligne n'a pas de borne de temps** (consigné le 24 décembre 2026, session securite-bombes, relecteur). `xref::Budget` compte les lignes de la sortie finale, pas les octets des étages intermédiaires : avec `[/FlateDecode /FlateDecode /ASCIIHexDecode]`, 60 sections (43 Ko) coûtent 7,7 s à `fyp info`. Remède : débiter les octets décodés par étage. *(Inutile si le point 1 est corrigé.)*
- [ ] **Les titres de signets et les valeurs des destinations nommées n'ont pas de plafond de mémoire** (consigné le 24 décembre 2026, session securite-bombes, relecteur). `navigation::outline` garde une copie du titre par signet, même quand tous désignent la même chaîne compressée ; `Targets::name_tree` plafonne le nombre d'entrées, pas leur taille. Lu dans le code, aucun fichier d'attaque construit. Même famille que « Une adresse de lien encodée peut tripler en mémoire ». Remède : débiter `Document::expansion_cap`.
- [ ] **`ops::split` garde toutes les parties en mémoire, chacune avec son propre plafond** (consigné le 24 décembre 2026, session securite-bombes, relecteur). Un objet compressé de 16 Mio partagé par 1 000 pages, découpé page par page, demanderait 16 Gio à `fyp split`. Lu dans le code. Remède : un budget commun, ou rendre les parties une à une.
- [ ] **Le nouveau décodage d'un object stream en échec n'est débité que du poids de son erreur** (consigné le 24 décembre 2026, session securite-bombes, relecteur). `StreamCache::insert` retire de `reloads_left` une centaine d'octets pour un flux qui a pu en décoder 256 Mio avant d'échouer. Lu dans le code, effet non mesuré. Remède : débiter les octets décodés.

## Verdict

À ne pas committer en l'état : la table xref, le cache et le corpus sont solides, mais B1 laisse un PDF d'une quinzaine de Ko épuiser la mémoire dès l'ouverture, ce que la session devait empêcher et que `SECURITY.md` déclare réglé.

---

# Second tour

> Le texte d'origine de la seconde relecture n'a pas pu être enregistré mot
> pour mot : la session l'a perdu avant de l'écrire. Ce qui suit est le
> résumé de la session, pas les mots du relecteur.

Les points 1 à 6 du premier tour sont corrigés ou documentés. **B1 garde un
troisième chemin (bloquant)** : dans `ops::walk`, `Rc::make_mut` recopie
tout le dictionnaire hérité à chaque niveau de l'arbre qui redéfinit un
attribut, sans le débiter. Un PDF de 8 852 octets, 40 niveaux portant
chacun `/Rotate 0` sous une racine au `/Resources` de quatre millions
d'entiers, fait avorter `fyp links`.
