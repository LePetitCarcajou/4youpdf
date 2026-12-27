# Rampes et paliers

La méthode de développement de 4YouPDF : deux sortes de versions en
alternance, et une règle de périmètre pour chaque session de travail.

## Rampe : on ajoute

Une rampe ajoute des fonctionnalités. La dette qu'elle laisse derrière elle
est inscrite, pas dissimulée : au backlog (`backlog-technique.md`,
`backlog-ui.md`) ou dans les « Limites connues » d'un ADR, au moment où on
la laisse, avec ce qui la montre.

## Palier : on solde

Un palier n'ajoute rien : il solde la dette des rampes. Il se termine par un
tag, et par un dépôt où chaque phrase de la documentation est vraie.

## Nommage

Une rampe prend la version mineure suivante, `v0.X.0` ; le palier qui la
suit prend le patch suivant. Les versions jusqu'à v0.3.3 ont précédé cette
méthode et ne suivent pas ce nommage ; le premier palier est v0.3.4.

Le job `version-check` de `release.yml` lance
`python tools/check_version.py --tag <tag>` avant toute compilation. Rampe
ou palier, la règle est la même : le tag nomme exactement
`[workspace.package] version`.

| Tag | Ce qu'il est | Ce qui est exigé du workspace |
|---|---|---|
| patch nul, `v0.4.0` | une rampe | `[workspace.package] version` vaut exactement `0.4.0` |
| patch non nul, `v0.5.1` | un palier | `[workspace.package] version` vaut exactement `0.5.1` |

Une rampe ajoute des fonctionnalités, un palier solde leur dette : l'une
comme l'autre fait avancer la version du workspace, et son tag la nomme.
Sur un workspace à 0.5.1, `v0.5.1` passe donc ; `v0.5.2` et `v0.5.0` sont
refusés. Sur un workspace resté à 0.5.0, `v0.5.1` est refusé : la version
doit avancer avant le tag. Tout tag qui n'est pas `vMAJEUR.MINEUR.PATCH` en
trois nombres simples est refusé plutôt que deviné : `v0.3`, `v0.3.4-rc1`,
`v0.3.04`.

**Pourquoi la même règle.** Les fichiers d'une release portent la version
du workspace, la seule inscrite dans le build : `tools/package_app.py` les
nomme avec elle, et tauri-build l'écrit dans les propriétés de
l'exécutable. Jusqu'à v0.5.0, l'outil laissait un palier taguer
au-dessus d'un workspace resté à la version de sa rampe : la Release v0.3.4
attache ainsi `4YouPDF_0.3.3_x64-setup.exe`, et reste le seul cas où les
fichiers ne portent pas le numéro de leur release. Décision prise au palier
v0.4.1, le 20 septembre 2026 : la version du workspace avance au patch du
palier. Elle est devenue une règle de l'outil au palier v0.5.1, pour que
l'écart ne puisse pas revenir.

## Règle de périmètre

Chaque session a un objectif écrit. Une trouvaille faite pendant la session
va au backlog, sauf si elle empêche d'atteindre cet objectif : alors
seulement elle devient une tâche de la session, même si la correction tient
en deux lignes, même si elle est évidente. La règle vaut pour les rampes
comme pour les paliers.

Exemple réel, le 13 septembre 2026 : une session de re-base des versions a
produit deux jobs CI (`msrv-product`, `msrv-plugin-api`), un épinglage
d'action par SHA et une analyse du contrat des modules. Tous utiles, aucun
demandé : selon la règle, chacun serait allé au backlog.

## Grille de sortie de palier

À recopier et cocher dans la PR qui clôt le palier. Une case ne se coche que
sur une vérification faite pendant le palier.

- [ ] Documentation vraie : aucune affirmation fausse ou périmée, aucune
      vérification ancienne présentée comme actuelle.
- [ ] Aucun code mort.
- [ ] Dette de sécurité traitée, ou reportée avec sa condition de
      déclenchement écrite.
- [ ] `cargo deny check` vert, et chaque dépendance nouvelle justifiée.
- [ ] PDFium à jour : version récente dans `tools/fetch_pdfium.py`, ou
      raison écrite de garder l'ancienne.
- [ ] Versions cohérentes : le tag passe
      `python tools/check_version.py --tag vX.Y.Z` (voir « Nommage »), qui
      exige qu'il nomme la version du workspace, et les propriétés de
      `4YouPDF.exe` portent cette version.
- [ ] Corpus, fixtures et fuzz passés (`cargo test --workspace` ;
      `cargo test -p fyp-core --test corpus --release` après
      `tools/fetch_corpus.py` ; fuzz de la CI).
- [ ] Backlog à jour.
