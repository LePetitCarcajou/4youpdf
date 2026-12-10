# Session miroir-codeberg — Une copie du dépôt hors de GitHub

Brief écrit le 10 décembre 2026 dans le cloud ; Martin a dit oui au
robot qui pousse la copie le même jour. Il ne peut pas tourner avant que Martin ait fait les deux
gestes de « Avant la session », qu'aucune session ne peut faire à sa
place (créer un compte et un jeton sont des actions de sa personne).

**Type** : outillage, hors rampe et palier (rien dans le logiciel livré) ·
**Lancement** : `/session miroir-codeberg`, **dans le cloud** ·
**Arrêt en phase 1** : non · **Code de production** : aucun changement ;
seulement `.github/workflows/` et la documentation. Pas de dépendance
nouvelle (aucune action tierce : la copie se fait par `git push`).

## Pourquoi

ADR 0001 : « Hébergement : GitHub + miroir Codeberg ». `docs/charte.md`,
promesse 3, relève que le miroir n'existe pas : le projet dépend du seul
GitHub. Codeberg est un hébergeur à but non lucratif (association
allemande) qui fait tourner Forgejo, un logiciel libre.

Ce que dit Codeberg (vérifié le 10 décembre 2026) : il n'accepte plus de
nouveau miroir qui irait **chercher** un dépôt ailleurs, parce que ces
miroirs abandonnés consommaient ses ressources ; il conseille de
**pousser** soi-même une copie (`git push --mirror`). Sources :
<https://docs.codeberg.org/getting-started/faq/> et
<https://blog.codeberg.org/mirror-repos-easily-created-consuming-resources-forever.html>.

## Avant la session (Martin)

1. Créer un compte sur <https://codeberg.org> et un dépôt vide
   `4youpdf`, public, sans fichier initial. Dans ses réglages, désactiver
   les tickets et les pull requests, et écrire dans la description que
   le développement se fait sur GitHub (une copie à jour, pas un second
   lieu de travail).
2. Créer sur Codeberg un jeton d'accès (Settings → Applications →
   Generate token) limité au droit d'écrire dans les dépôts, et le
   ranger dans les secrets du dépôt GitHub sous le nom `CODEBERG_TOKEN`
   (GitHub → Settings → Secrets and variables → Actions). Le jeton ne
   passe jamais par une conversation avec Claude.

## Objectif

À chaque changement de `main` et à chaque tag poussé sur GitHub, un
workflow pousse la même chose sur Codeberg : `main` et les tags, rien
d'autre (pas les branches `claude/…` de travail). Le README et
`docs/charte.md` disent où est le miroir.

## Décisions déjà prises (Martin, 10 décembre 2026)

1. **Un workflow `.github/workflows/mirror.yml`**, déclenché par `push`
   sur `main` et sur les tags `v*` : `actions/checkout` épinglé par SHA
   comme ailleurs, historique complet, puis `git push` de `main` et des
   tags vers Codeberg avec le jeton. Pas d'envoi forcé : si Codeberg a
   divergé, le workflow échoue et le dit, plutôt que d'écraser.
2. **Le jeton n'apparaît jamais dans un journal** : passé par une
   variable d'environnement, jamais dans l'URL écrite à l'écran.
3. **Le réseau de la CI n'est pas celui du logiciel** : ce workflow
   n'entre pas dans le logiciel livré, comme les scripts `tools/fetch_*`
   (`docs/charte.md`, promesse 2, « Hors du logiciel livré »).

## Questions laissées à la session

- Pousser aussi les Releases (binaires) sur Codeberg, ou seulement le
  code ? Proposé : seulement le code ; les binaires restent vérifiables
  par leurs empreintes et leur attestation.

## Hors périmètre

- Déplacer le développement sur Codeberg ; une seconde CI chez Codeberg.

## Critère de fin

- `actionlint` (avec shellcheck) ne signale rien sur le workflow.
- Un premier envoi réussi, visible sur Codeberg, après la fusion (le
  workflow ne tourne qu'une fois sur `main`) : c'est la seule case de la
  checklist manuelle.
- `README.md` (une ligne « Miroir : … »), `docs/charte.md` (promesse 3 :
  le manque devient « En place »), `docs/adr/0001` inchangé.

## Pour le testeur

- Le workflow ne se déclenche ni sur une pull request, ni sur une
  branche `claude/…` ; il ne peut rien supprimer chez Codeberg.

## Pour le relecteur

- Aucun secret dans un journal ; actions épinglées ; permissions du
  workflow réduites à la lecture du dépôt (`contents: read`).

## Après la session (Martin)

Fusionner la pull request, puis vérifier sur Codeberg que `main` et les
tags sont arrivés.
