# Session securite-bombes-2 — Signets, liens, fusion et découpage ont leur plafond de mémoire

**Type** : correctif de sécurité hors série, suite de `securite-bombes`
(pull request 17) · **Lancement** : `/session securite-bombes-2` · **Arrêt
en phase 1** : non · **Crates autorisés** : `fyp-core`, et `fyp-cli` pour
l'appel de la décision 4 et l'écriture des parties de la décision 5. Pas de dépendance nouvelle. La session ne
touche pas `app/` : elle peut tourner dans le cloud.

> Martin a demandé cette session le 24 décembre 2026 (« oui vas y »), à la
> question « est-ce que je prépare une deuxième session pour les endroits
> encore sans limite (signets et liens, fusion, découpage) ? ». Il n'a pas
> validé les décisions une à une : elles prolongent celles qu'il a validées
> le même jour pour `securite-bombes`, et il les relit dans la pull request.

## À lire d'abord

- `docs/sessions/securite-bombes-rapport.md`, § 1 et § 6.
- `docs/architecture.md`, « Object streams » : les plafonds existants.
- `crates/fyp-core/src/ops.rs` : `Budget`, `walk`, `Builder`, `split`,
  `name_tree_pairs` ; `crates/fyp-core/src/navigation.rs` : `outline`,
  `links`, `Targets` ; `Document::expansion_cap` et `StreamCache`.
- Entrées de `docs/backlog-technique.md` visées :
  - « Une adresse de lien encodée peut tripler en mémoire, une fois par lien
    qui la partage » ;
  - « La fusion des arbres de noms et des champs de formulaire n'a pas de
    plafond de mémoire » ;
  - « Une fusion garde un cache de flux décodés par document » ;
  - « Les titres de signets et les valeurs des destinations nommées n'ont pas
    de plafond de mémoire » ;
  - « `ops::split` garde toutes les parties en mémoire, chacune avec son
    propre plafond ».

## Objectif

Lire les signets et les liens d'un PDF piégé, le fusionner ou le découper ne
fait plus avorter le programme faute de mémoire : l'opération s'arrête sur
une erreur qui nomme la limite, ou reste dans la borne. Rien ne change pour
un fichier lu aujourd'hui.

## Décisions

1. **Signets et liens débitent un plafond commun** par appel, celui de
   `Document::expansion_cap` : titres, adresses, arbre des destinations
   nommées. Au-delà, c'est une erreur, pas une liste tronquée en silence.
2. **La fusion compte tout ce qu'elle garde** : pages de tous les documents,
   champs de formulaire, destinations nommées, numéros attribués. La part
   fixe du plafond ne compte qu'une fois, quel que soit le nombre de
   documents ; la part proportionnelle s'additionne.
3. **Les caches d'une fusion tiennent ensemble dans un seul
   `max_retained`**, en plus du document en cours de copie. Les documents
   sont donc copiés l'un après l'autre.
4. **`Document` peut rendre ses flux décodés** à la demande de l'appelant.
   `fyp merge --pages` s'en sert après avoir compté les pages d'un fichier.
5. **Les parties d'un découpage ont un plafond commun**, assez large pour un
   vrai document dont chaque page porte les mêmes polices et images.
   `fyp split` ne garde pas toutes les parties : il les vérifie toutes, puis
   les écrit une à une (précisé après le premier passage du testeur, D6).
6. **Aucun fichier du corpus ne change de résultat**, commande par commande,
   comme à la session précédente.
7. **Les tests comptent du travail**, ni du temps ni la mémoire de la
   machine.

## Questions laissées à la session

- La valeur du plafond de la décision 5.
- Ce que `fyp-core` seul ne peut pas fermer dans la fenêtre, à consigner.

## Hors périmètre

- `app/` : la fenêtre construit elle-même ses parties et compte elle-même les
  pages avant de fusionner. Une ligne de backlog, pour une session sur le PC.
- Les durées (chaîne `/Prev`, relectures, `fyp links` page par page).
- Les autres constats de l'audit, déjà au backlog.

## Critère de fin

- Un test par famille (titres, adresses, destinations, champs, caches,
  découpage), qui aurait échoué avant.
- Les fichiers piégés de la session finissent sans arrêt brutal sous 5,5 Gio.
- `cargo test`, `cargo clippy` sur `fyp-core` et `fyp-cli`, et la
  compilation pour `wasm32-wasip1` au vert.
- `SECURITY.md`, `docs/architecture.md` et le backlog à jour.

## Pour le testeur

- Mémoire plafonnée à 5,5 Gio, fichiers sous
  `target/agents/securite-bombes-2/`.
- Titres et adresses partagés par des milliers de signets ou de liens ;
  arbre de noms aux valeurs énormes ; formulaires ; fusion de vingt petits
  fichiers piégés, avec et sans `--pages`, le même fichier répété ; sélection
  qui reprend une page mille fois ; découpage page par page.
- De vrais documents fusionnés à plusieurs dizaines, pour montrer que
  l'ordre de copie nouveau donne un document équivalent.

## Pour le relecteur

- Que rien de gardé en mémoire n'échappe au plafond dans `navigation.rs` et
  `ops.rs`.
- Que la copie document par document garde les liens, les signets, les
  destinations et les champs d'une fusion.
- Que `SECURITY.md` ne promet rien de faux.
