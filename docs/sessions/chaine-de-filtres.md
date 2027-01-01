# Session chaine-de-filtres — Un flux piégé par ses filtres ne fige plus l'ouverture

**Type** : correctif de sécurité, palier v0.6.2, session ajoutée avant la
clôture · **Lancement** : `/session chaine-de-filtres` · **Arrêt en
phase 1** : non · **Crates autorisés** : `fyp-core`. Aucune dépendance
nouvelle, `Cargo.lock` inchangé.

> Brief rédigé par Claude le 1er janvier 2027, sur le PC de Martin, d'après
> le backlog. La session a été annoncée à Martin, qui ne l'a ni refusée ni
> validée en détail : les décisions ci-dessous sont des recommandations, et
> c'est en relisant la pull request qu'il les accepte ou non.

## À lire d'abord

- `docs/backlog-technique.md` : « La chaîne de filtres d'un flux n'a pas de
  longueur maximale » (visée) ; « Une chaîne `/Prev` dont les sections
  décodent beaucoup et ne rendent aucune ligne n'a pas de borne de temps »
  et « Les object streams d'un fichier reconstruit sont tous décodés à
  l'ouverture » (voisines).
- `crates/fyp-core/src/filters.rs` : `filter_chain`,
  `decode_stream_counting`, `inflate_bounded`.
- `crates/fyp-core/src/signature.rs` et `tests/signature.rs` : la recherche
  d'une signature compte ce que les filtres traitent.

## Ce qui a été mesuré avant d'écrire

`fyp info` 0.6.1 plus `main` au 1er janvier 2027, en release, sur le PC de
Martin. Le catalogue du fichier est dans l'object stream piégé.

| Chaîne | Taille | Durée |
|---|---|---|
| Flate, Flate (250 Mio), 100 `/Crypt` | 1,7 Ko | 9,3 s |
| Flate, Flate (250 Mio), 400 `/Crypt` | 3,8 Ko | plus de 25 s |
| Flate, Flate, Flate de 1 Mio de blocs fixes vides | 0,6 Ko | 3,1 s |
| la même, 16 Mio de blocs vides | 0,6 Ko | plus de 25 s |

Un plafond sur le seul nombre de filtres ne suffit donc pas : trois filtres
figent l'ouverture. Ce qui coûte est ce qu'un filtre passe au suivant.

Dans les 4 529 PDF du corpus, 163 flux enchaînent des filtres : deux au
plus (trois dans un seul fichier, aux noms inventés). Ce qu'un filtre y
passe au suivant ne dépasse jamais 8,6 fois les octets du flux dans le
fichier, ni ces octets plus 129 Ko.

## Objectif

Décoder un flux ne coûte jamais plus qu'un travail borné par sa taille dans
le fichier, plus un seul étage final sous `max_output`. Les fichiers du
tableau s'ouvrent ou sont refusés en moins d'une seconde, et aucun fichier
du corpus aujourd'hui lu ne cesse de l'être.

## Décisions retenues (recommandation de Claude, 1er janvier 2027)

1. **Dix filtres au plus par flux.** Au-delà, erreur de limite, avant de
   résoudre le moindre nom.
2. **Ce que les filtres d'un flux se passent de l'un à l'autre est borné**,
   en somme : 64 Kio, plus 16 fois les octets du flux dans le fichier,
   jamais plus que `max_output`. Le dernier étage garde `max_output`.
3. **Le refus est une `Error::LimitExceeded`**, comme les autres plafonds :
   une réécriture s'arrête et le dit, au lieu de laisser l'objet de côté.
4. **Ni `DecodeLimits` ni `Error` ne changent de forme** : ce sont des
   types publics, et la pull request 44, ouverte, touche les mêmes
   fichiers.
5. **Le corpus le prouve** : mêmes chiffres avant et après.

## Questions laissées à la session

- Le texte des deux erreurs.
- Ce que devient le test de la recherche d'une signature qui comptait sur
  une chaîne aujourd'hui refusée.

## Hors périmètre

- `app/`, `fyp-cli`, `fyp-host` : aucun changement.
- Beaucoup de flux piégés dans un même fichier : entrées de backlog
  voisines, à mesurer de nouveau et à mettre à jour. (Ce brief disait ce coût
  proportionnel à la taille du fichier ; le testeur a montré que non.)
- Le temps que PDFium, qui lit le fichier de son côté, passe sur les mêmes
  fichiers : mesuré si possible, corrigé ailleurs.

## Critère de fin

- Un test par famille (trop de filtres, sortie intermédiaire trop grosse,
  blocs vides), qui aurait échoué avant, et qui borne du travail, pas du
  temps ; une fixture dans `tests/fixtures/`.
- Les fichiers du tableau en moins d'une seconde.
- Corpus identique, cause par cause.
- `cargo test -p fyp-core`, `cargo clippy -p fyp-core --all-targets -- -D
  warnings`, `cargo build -p fyp-core --target wasm32-wasip1` au vert, et
  `cargo test` sur `fyp-cli` et `fyp-app`, qui en dépendent.
- `docs/architecture.md`, `docs/feuille-de-route.md` et les backlogs à jour.

## Pour le testeur

- Contourner les deux plafonds : chaînes de dix filtres juste sous la
  limite, chemins de lecture différents (object stream, flux xref, chaîne
  `/Prev`, fichier reconstruit, flux chiffré), `/Filter` par référence,
  prédicteurs, filtres qui grossissent (`z` d'ASCII85, RunLength).
- Un fichier sain refusé à tort : flux minuscules, double compression,
  `/Filter` vide ou nul.
- `fyp info`, `rewrite`, `links`, `outline`, et l'ouverture par
  `app/src/session.rs`, sans ouvrir de fenêtre. `target/agents/
  chaine-de-filtres/probes/gen.py` fabrique les fichiers du tableau et
  `fyp-before.exe`, à côté, est le programme d'avant la session.

## Pour le relecteur

- Que les deux plafonds valent pour tous les appels de `filter_chain`.
- Que le test échoue sans le correctif, et que le compteur de la recherche
  d'une signature reste juste.
- Que rien hors `crates/fyp-core`, `tests/fixtures/` et `docs/` n'a changé.

## Après la session (Martin)

1. Relire la pull request, la fusionner en *squash*.
2. Clôture du palier v0.6.2, en session à part.
