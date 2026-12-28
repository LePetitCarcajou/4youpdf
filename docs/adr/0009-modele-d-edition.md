# ADR 0009 — Le modèle d'édition : une couche de changements et un journal

**Statut** : accepté — 2026-12-28 (Martin, sur l'étude « Modèle d'édition
de 4YouPDF », issue de l'inspection d'architecture du même jour). Aucun
code n'accompagne cet ADR : il fixe la cible et le chemin, chaque étape a
son brief.

## Contexte
Jusqu'à la version 0.6.2, un document ouvert est un bloc d'octets que
personne ne modifie. `fyp_core::Document` emprunte ces octets et ne sait
que lire. Chaque rotation ou fusion fabrique un fichier neuf en entier
(`ops::*` puis `Writer`), le relit, et ce fichier remplace le document
(`app/src/session.rs`) ; le processus de rendu le reçoit de nouveau en
entier. L'ordre des pages et l'historique vivent dans la page web
(`app/ui/src/history.ts`) : annuler une rotation, c'est demander la
rotation inverse. Enregistrer, c'est toujours écrire un fichier refait.

Ce modèle a trois qualités à garder : il est simple, le fichier d'origine
n'est jamais abîmé, et tout résultat est relu avant d'être accepté.

Il a trois limites, que la suite de la feuille de route rend bloquantes :

- le coût d'un geste grandit avec la taille du fichier, alors que la
  v0.11.0 (écrire sur une page), les annotations et les formulaires font
  beaucoup de petits changements ;
- l'annulation ne marche que pour un geste qui a un inverse exact ;
- un fichier refait en entier casse toute signature électronique qu'il
  portait (ISO 32000-2, 12.8) : l'avertissement de la v0.6.2 le dit à
  l'utilisateur, sans lui offrir d'autre choix.

Quatre façons de faire ont été comparées : garder le modèle actuel et lui
greffer une seconde écriture ; rejouer une liste de gestes sur l'original ;
poser une couche de changements sur l'original ; charger tout le document
dans une structure modifiable. MuPDF tient un journal des opérations dans
sa bibliothèque et sait enregistrer par ajout ; pdf.js écrit les objets
changés à la suite des octets d'origine ; qpdf, qui réécrit toujours tout,
est un outil de transformation et non un éditeur (documentation de ces
projets, lue le 28 décembre 2026 ; leur code n'a pas été lu).

## Décision
1. **Le fichier d'origine n'est jamais modifié, même en mémoire.** Les
   octets lus à l'ouverture restent tels quels jusqu'à la fermeture du
   document.
2. **Une couche de changements, tenue par le noyau.** À côté de
   l'original, `fyp-core` garde les objets remplacés, les objets nouveaux
   et les objets retirés. Lire un objet, c'est regarder d'abord dans la
   couche, sinon dans l'original. La lecture paresseuse du noyau reste.
3. **Un journal des gestes, tenu par le noyau.** Chaque geste (tourner,
   fusionner, déplacer ou retirer une page, plus tard écrire, annoter,
   remplir) ajoute une entrée qui dit ce qu'il a changé dans la couche.
   Annuler, c'est défaire la dernière entrée ; refaire, la rejouer. Aucun
   changement n'atteint la couche sans passer par le journal.
4. **L'historique quitte la page web.** La fenêtre affiche « annuler » et
   « refaire » et les demande ; elle ne tient plus ni l'ordre des pages ni
   l'état « modifié ». « Y a-t-il des changements non enregistrés ? » a
   une seule réponse : le journal a-t-il bougé depuis le dernier
   enregistrement. La ligne de commande et les modules passent par le
   même mécanisme.
5. **Deux façons d'enregistrer.**
   - *Copie propre*, par défaut : le fichier est refait en entier, comme
     aujourd'hui, et relu avant d'être écrit. Rien de ce qui a été retiré
     n'y reste.
   - *Par ajout* (ISO 32000-2, 7.5.6) : l'original intact, la couche
     écrite à la suite. Une signature existante reste valide.
6. **L'enregistrement par ajout est réservé aux documents signés**, quand
   il faut garder la signature, et la fenêtre le dit clairement. Il ne
   retire rien du fichier : une page supprimée ou un texte effacé reste
   dans les octets d'origine, caché mais récupérable. C'est la famille de
   fuite que la v0.6.1 a corrigée à l'extraction ; il ne devient donc
   jamais le comportement par défaut.
7. **L'historique dure jusqu'à la fermeture du document**, y compris
   après un enregistrement, **dans une limite de mémoire obligatoire**. La
   couche et le journal sont comptés dans un budget ; quand il est
   atteint, les gestes les plus anciens cessent d'être annulables, et
   l'interface le dit. Un fichier hostile ne peut pas faire grossir la
   couche sans borne.
8. **L'aperçu avant application** (ADR 0004) se fait sur une couche
   d'essai, par le même chemin que le vrai geste, que l'on garde ou que
   l'on jette.
9. **`fyp-core` change, mais de façon rare, maîtrisée et documentée.**
   Voir « Règle pour toucher le noyau ».

## Règle pour toucher le noyau
Martin, le 28 décembre 2026 : le noyau peut bouger étape par étape, à
condition que ce soit très bien documenté, maîtrisé, et pas à tout bout de
champ. En conséquence, pour chaque étape ci-dessous qui touche
`crates/fyp-core` :

- un brief dans `docs/sessions/` l'autorise, et dit exactement quels
  fichiers et quelles fonctions publiques il ouvre ; rien d'autre du
  noyau ne bouge dans la session (CLAUDE.md, arrêt 4) ;
- une étape = une session = une demande de fusion ; les changements du
  noyau sont regroupés dans ces étapes, jamais glissés dans une session
  qui porte sur autre chose ;
- le rapport de la session liste chaque changement de l'API publique du
  noyau, et `docs/architecture.md` est mis à jour dans la même demande de
  fusion ;
- cet ADR est complété à chaque étape (section « Mise en œuvre », à
  créer à la première), pour qu'il reste vrai ;
- les invariants du noyau tiennent à chaque étape : pas d'`unsafe`, pas
  de panique sur une entrée, compilation pour `wasm32-wasip1`, lecture
  tolérante et écriture stricte.

## Chemin
Chaque étape laisse le logiciel dans un état qui marche ; rien de visible
ne casse entre deux étapes.

| Étape | Ce qui est fait | Preuve | Où |
|---|---|---|---|
| 1. La couche | Le noyau lit « original + couche ». La rotation passe par la couche | Le fichier produit est identique à celui d'avant, sur tout le corpus | Cloud |
| 2. Le journal | Annuler et refaire dans le noyau : rotation, fusion, ordre des pages ; budget mémoire | Faire, annuler, refaire dans tous les ordres redonne le même document ; test du budget | Cloud |
| 3. La fenêtre | L'historique de la page web devient l'affichage de celui du noyau | Scripts de `tools/ui_smoke/` ; essai sur le PC | PC |
| 4. L'ajout | Le noyau écrit la couche à la suite de l'original ; l'avertissement de la v0.6.2 offre le choix | Un PDF signé puis modifié reste valide pour un outil extérieur | Cloud, puis PC |
| 5. Écrire sur une page | Première fonction bâtie dessus (v0.11.0) | La fonction | PC |
| 6. Les modules | Un module rend un changement, pas seulement un fichier entier | Nouvelle version de `fyp-plugin-api` (changement cassant, ADR 0002) | Avant de figer le contrat des modules |

Ordre : le texte lu par le noyau vient d'abord (bloc A, décidé le
27 décembre 2026), puis les étapes 1, 2 et 4, qui ne touchent pas la
fenêtre et se font dans le cloud, une à la fois. Les étapes 1 à 4 sont
finies avant l'ouverture de la v0.11.0.

## Ce que cet ADR ne tranche pas
Chaque point est à décider dans le brief de l'étape citée, ou par un
complément à cet ADR.

- **Ce qu'on a le droit de changer après une signature.** Une signature
  qui reste valide ne rend pas tout changement permis : le signataire
  peut limiter les changements (ISO 32000-2, 12.8.2.2), et certains
  lecteurs signalent tout ajout. À étudier avec la validation des
  signatures (bloc D) ; d'ici là, l'étape 4 se limite à ne pas casser la
  signature et à le dire.
- **L'ajout sur un fichier chiffré ou à table d'objets compressée**
  (ISO 32000-2, 7.5.8) : étape 4.
- **La forme exacte de la couche et d'une entrée du journal** (types,
  API publique du noyau) : étapes 1 et 2.
- **La valeur du budget mémoire** et ce que voit l'utilisateur quand un
  geste ancien n'est plus annulable : étape 2 pour la valeur, étape 3
  pour l'écran.
- **La lecture du fichier par blocs** (palier mémoire) : chantier à part.
  Ce modèle est compatible, l'original n'étant que lu.

## Conséquences
- Le coût d'un geste dépend de la taille du changement, plus de celle du
  fichier.
- L'annulation vaut pour tout geste, dans la fenêtre, la ligne de commande
  et les modules.
- Garder une signature devient possible ; c'est un choix montré à
  l'utilisateur, jamais un défaut.
- Le noyau gagne un état modifiable : c'est le changement le plus
  profond depuis sa création. L'étape 1 touche la lecture des objets,
  son cœur ; c'est pourquoi elle ne change rien de visible et se prouve
  par comparaison avec le résultat d'avant.
- Deux écritures sont à tenir (copie propre, ajout). La copie propre
  reste la référence : l'ajout doit redonner, une fois relu, le même
  document qu'elle.
- Le journal et la couche doivent rester d'accord. La règle « aucun
  changement hors du journal » (point 3) est vérifiée par des tests, pas
  par convention.
- `history.ts` et l'état « modifié » de la page web disparaissent à
  l'étape 3 ; d'ici là, ils restent tels quels.

## Tests
Aucun à cette date : cet ADR ne change pas de code. Chaque étape écrit
les siens, et la colonne « Preuve » du chemin dit ce qu'ils doivent
montrer.
