# Session lecture-des-pages — Un petit PDF aux pages longues à lire ne fige plus la fenêtre ni les liens

**Type** : correctif de sécurité, palier v0.6.3, session unique ·
**Lancement** : `/session lecture-des-pages` · **Arrêt en phase 1** : non ·
**Crates autorisés** : `fyp-core`, `fyp-cli` (commande `links`), `app`
(lecture des pages et des liens, sans commande ni écran nouveaux). Aucune
dépendance nouvelle, `Cargo.lock` inchangé.

> Martin a accepté le 1er janvier 2027 de sortir la 0.6.2 d'abord, puis de
> corriger ce piège dans une petite 0.6.3, avant le nouveau visuel. Le brief
> et ses choix techniques sont de Claude.

## À lire d'abord

- `docs/backlog-technique.md` : « `ops::pages` ne compte pas le texte qu'il
  parcourt » (visée) ; « Ouvrir un document bloque la fenêtre le temps de le
  lire » (voisine).
- `docs/sessions/v0.6.2-cloture-tests.md`, D1 et D2 : mesures et tests à
  ajouter.
- `crates/fyp-core/src/signature.rs` : une lecture déjà bornée dans le temps ;
  `document.rs` : `text_read` ; `ops.rs` : `walk`, `Builder` ;
  `navigation.rs` : `links`, `Targets`.
- `app/src/session.rs` : `describe`, `page_infos`.

## Ce qui a été mesuré avant d'écrire

Programmes de `main` (`f1ade4e`), en release, sur le PC de Martin.

| Fichier fabriqué | Taille | Durée |
|---|---|---|
| 1 000 pages, ouvertes dans la fenêtre | 11,6 Ko | 3,1 s, figée |
| 5 000 pages, de même | 60 Ko | 15,6 s, figée |
| 20 000 pages, de même | 238 Ko | 62 s, figée |
| 5 000 pages, `fyp pages extract` | 60 Ko | 31 s |
| 50 pages, `fyp links` | 1 Ko | 8 s |
| 200 pages, `fyp links` | 2,8 Ko | 125 s |

Chaque page est un petit objet précédé de 7 Mio de blancs dans un même object
stream (ISO 32000-2, 7.5.7), décodé une seule fois mais reparcouru à chaque
page. `fyp links` relit en plus tout l'arbre des pages pour chaque page.

## Objectif

Une opération (lire les pages, les liens, les signets, extraire, fusionner,
réécrire) parcourt un texte borné par la taille du fichier, plus une
constante. Aucun fichier du corpus aujourd'hui lu ne cesse de l'être.

## Décisions retenues (recommandation de Claude, 1er janvier 2027)

1. **Une lecture bornée, `Reading`**, que les fonctions reçoivent à la place
   du document : le compilateur montre ainsi celles qui lisent sans borne.
2. **La borne de la recherche d'une signature**, 32 Mio plus 16 fois le
   fichier, désormais commune.
3. **La borne est par opération**, pas par document : un document gardé
   ouvert des heures ne s'use pas.
4. **Au-delà, une `Error::LimitExceeded`**, jamais un résultat tronqué sans un
   mot.
5. **`LinkReader` lit l'arbre des pages une fois** pour les liens de toutes
   les pages ; `fyp links` s'en sert, et la fenêtre aussi.
6. **La réécriture est bornée aussi** (`Writer::write`) : même cause, même
   remède.

7. **La cible d'un nom est retenue** : une destination nommée géante n'est
   pas recopiée pour chaque lien (ajouté après le testeur, D1).

## Hors périmètre

- Passer l'ouverture hors du fil principal, avec un état « en cours » :
  l'entrée voisine du backlog, qui demande un écran.
- Le changement de version, le tag et la publication : la clôture.

## Critère de fin

- Une fixture ; un test pour les pages, l'extraction, les liens, la
  réécriture, et l'ouverture dans l'application, qui auraient échoué avant.
- Les fichiers du tableau en deux secondes au plus.
- Corpus identique, cause par cause ; copies comparées elles aussi.
- `cargo test` sur `fyp-core`, `fyp-cli` et `fyp-app`, `cargo clippy` sur les
  mêmes, compilation `wasm32-wasip1`.
- `SECURITY.md`, `docs/charte.md`, `CHANGELOG.md`, `docs/architecture.md`,
  `docs/feuille-de-route.md`, `docs/reprise-pc.md` et backlogs à jour.

## Pour le testeur

- Contourner la borne : objets longs ailleurs que dans les pages (`/MediaBox`,
  `/Annots`, `/Dests`, signets), texte lent à lire, objets cassés, document
  reconstruit, chiffré, fusion de plusieurs fichiers, découpage.
- Un document sain refusé à tort : gros, très compressé, aux listes partagées.
- `target/agents/lecture/gen.py` fabrique les fichiers ;
  `target/agents/v0.6.3-before.exe` est `fyp` d'avant la session.
