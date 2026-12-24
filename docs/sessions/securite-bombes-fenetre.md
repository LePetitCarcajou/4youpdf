# Session securite-bombes-fenetre — Le découpage et la fusion de la fenêtre ont leur plafond de mémoire

**Type** : correctif de sécurité hors série, suite de `securite-bombes-2`
(pull request 19) · **Lancement** : `/session securite-bombes-fenetre`,
**sur le PC de Martin** (elle change `app/`, arrêt 8 dans le cloud) ·
**Arrêt en phase 1** : non · **Crates autorisés** : `app/` (fyp-app). Le
noyau ne bouge pas. Pas de dépendance nouvelle.

> Martin a lancé cette session le 24 décembre 2026 (« ok go »), en réponse
> au point du coordinateur « la même protection dans la fenêtre du
> logiciel, puis la session des signets et des liens ». Les décisions
> ci-dessous reprennent le remède que l'entrée de backlog décrit et ce que
> `fyp split` et `fyp merge --pages` font déjà depuis la pull request 19 ;
> Martin les relit dans la pull request.

## À lire d'abord

- `docs/sessions/securite-bombes-2-rapport.md`, § 1 et § 5.
- `crates/fyp-cli/src/main.rs` : `Parts`, `KEPT_PARTS`, `most_split_bytes`,
  l'appel de `Document::release_decoded` dans `fyp merge --pages`.
- `app/src/session.rs` : `Session::split_with`, `merge_with`,
  `open_source`, `candidates`.
- Entrée de `docs/backlog-technique.md` visée : « Dans la fenêtre, un
  découpage et une fusion d'un fichier piégé peuvent encore épuiser la
  mémoire ».

## Objectif

Un fichier piégé de quelques kilo-octets ne fait plus épuiser la mémoire à
la fenêtre quand on le découpe ou qu'on le fusionne : le découpage refuse
des parties qui pèseraient bien plus que le fichier ne le justifie, et ne
garde en mémoire qu'une part bornée de ses parties ; la fusion ne garde pas
les flux décodés de chaque fichier compté.

## Décisions déjà prises (Martin, 24 décembre 2026)

1. **Le découpage de la fenêtre suit `fyp split`.** Les parties sont toutes
   construites et vérifiées avant la première écriture (rien ne change à la
   règle « un découpage refusé n'écrit rien »). Leur poids total est borné
   comme celui de `fyp split` (huit fois le fichier par partie, plus
   2 Gio) ; au-delà, le découpage est refusé avec un message en français
   et rien n'est écrit. Seules les premières parties tenant dans 1 Gio
   restent en mémoire ; les autres sont reconstruites au moment de leur
   écriture, à partir du document rouvert.
2. **La fusion lâche les flux décodés après le comptage**, comme
   `fyp merge --pages` : chaque fichier ajouté appelle
   `Document::release_decoded` après qu'on a compté ses pages, et le
   document ouvert aussi avant la fusion. La bannière (`candidates`) ne
   garde déjà aucun document.
3. **La logique reste dans `app/src/session.rs`.** Le code de `fyp-cli`
   n'est pas partagé (un crate ne dépend pas de la CLI) : la petite
   structure est recopiée, avec ses tests, comme `settle_replacing` à la
   clôture de v0.5.1.

## Questions laissées à la session

- Comment rendre les plafonds réglables dans les tests sans changer
  l'interface publique de `Session`.

## Hors périmètre

- « Fusionner des dizaines de fois un même vrai fichier dense peut encore
  épuiser la mémoire » (noyau) ; le remplissage du disque par un découpage
  page à page : backlog.

## Critère de fin

- Un test montre qu'un découpage dont les parties dépassent le plafond est
  refusé sans rien écrire, et qu'un découpage dont les parties ne tiennent
  pas toutes en mémoire écrit des fichiers identiques à ceux d'avant.
- La fusion lâche les flux décodés après le comptage : le cache n'est pas
  observable hors du noyau, qui ne bouge pas ; le testeur le mesure par la
  mémoire de la fenêtre.
- `cargo test -p fyp-app`, `cargo clippy -p fyp-app --all-targets -- -D
  warnings`, `python tools/build_ui.py` au vert ;
  `tools/ui_smoke/extract_split.py` et `merge_pages.py` passent.
- Entrée de backlog fermée ; `SECURITY.md` et `docs/architecture.md` à jour.

## Pour le testeur

- Le fichier piégé de `securite-bombes-2` découpé page à page dans la
  fenêtre, et fusionné avec lui-même ; la mémoire de la fenêtre pendant
  l'opération.

## Pour le relecteur

- Que la règle « rien n'est écrit si un découpage est refusé » tient
  encore, partie reconstruite comprise.

## Après la session (Martin)

1. Relire et fusionner la pull request, puis `/session v0.6.0-B`.
