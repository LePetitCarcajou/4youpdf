# Étude — annoter, dessiner, mettre en gras

Faite le 2 janvier 2027, à la demande de Martin : pouvoir surligner,
barrer, dessiner avec une palette, et mettre en gras ou en italique un
passage déjà écrit, « en vérifiant les technos ». Ce qu'elle fixe est dans
`docs/feuille-de-route.md` (§ 4 à 6). Aucun code du produit n'a changé.

## En bref

| Demande | Faisable ? | Comment | Attend |
|---|---|---|---|
| Surligner, souligner, barrer, ajouter une note | oui | une annotation, posée par-dessus la page | la position du texte (v0.10.0) |
| Dessiner à main levée | oui | une annotation `Ink`, posée par-dessus la page | le modèle d'édition (ADR 0009) |
| Gras, italique sur un texte qu'on ajoute soi-même | oui | on choisit la police du texte ajouté | la v0.11.0 |
| Gras, italique sur un texte déjà dans le PDF | oui, **sans changer de police** | les mêmes lettres, épaissies ou penchées | savoir réécrire le contenu d'une page |

## Surligner, barrer, dessiner

- La norme a un type d'annotation pour chaque geste : `Highlight`,
  `Underline`, `StrikeOut` (ISO 32000-2, 12.5.6.10), `Text` pour la note
  (12.5.6.4), `Ink` pour le dessin (12.5.6.13). Le contenu de la page ne
  change pas : l'annotation se retire, et un autre lecteur la reconnaît.
- **Le noyau écrit toujours l'apparence** (`/AP`), c'est-à-dire le dessin
  tout fait de l'annotation. PDF 2.0 l'exige, à quelques exceptions près
  (errata de 12.5.2), et un lecteur n'a alors rien à deviner. PDFium sait
  en fabriquer une quand elle manque, mais pas tous les lecteurs : hayro ne
  dessine rien (`docs/mesure-hayro.md`).
- Le surlignage se pose en mode de fusion `Multiply` : le texte reste noir
  sous la couleur.
- Essayé : un surlignage et un trait écrits ainsi sortent pareils dans
  PDFium et dans Poppler, deux moteurs indépendants.
- `/InkList` garde les points du trait, `/AP` son dessin lissé. `/Path`, le
  tracé courbe de PDF 2.0, ferait ignorer `/InkList` aux lecteurs qui le
  connaissent (errata de 12.5.6.13) : on écrit `/InkList` seul.
- Dans la fenêtre, la souris, le doigt et le stylet arrivent par les mêmes
  événements que le glissement d'une page (`viewer.ts`, `pointerdown`). Le
  trait en cours se dessine dans la page web ; le noyau ne reçoit que le
  trait fini. Aucune dépendance n'est nécessaire. Le retard du trait au
  stylet est à mesurer sur le PC ; Edge propose une interface pour le
  réduire (`navigator.ink`), à n'employer que si la mesure le demande.

## Gras et italique sur un texte existant

### Pourquoi on ne change pas de police

- Un PDF n'emporte d'habitude que les lettres dont il se sert. Dans
  l'essai, chaque police incorporée n'avait qu'une vingtaine de caractères,
  et aucune n'avait sa version grasse.
- La version grasse peut ne pas être sur l'ordinateur, et une police au nom
  voisin n'a pas les mêmes formes : la page serait enlaidie. C'est la
  crainte de Martin, et elle est fondée.
- Même la bonne police grasse est plus large. La fin de la ligne se
  décalerait ou déborderait :

| Police | le mot « important » en vrai gras | la ligne entière en vrai gras |
|---|---|---|
| Liberation Sans (mêmes largeurs qu'Arial) | + 10,6 % | + 8,2 % |
| Carlito (mêmes largeurs que Calibri) | + 2,7 % | + 2,2 % |
| Liberation Serif (mêmes largeurs que Times New Roman) | + 11,4 % | + 7,0 % |

### Ce qu'on fait à la place

Garder les lettres du document et changer la façon de les dessiner :

- **gras** : remplir la lettre et tracer son contour (mode de rendu 2,
  ISO 32000-2, 9.3.6), dans la couleur du texte, d'un trait proportionnel
  au corps (3 % dans l'essai) ;
- **italique** : pencher la lettre par la matrice du texte (9.4.2), de 12°,
  puis remettre la suite de la ligne à sa place exacte.

![Essai : original, gras, italique, gras et italique](etude-annotation/essai-gras-italique.png)

Essayé sur un PDF produit par LibreOffice, avec trois polices. Le mot qui
suit garde la même position au centième de point, le texte se copie toujours
à l'identique, et le résultat est le même dans PDFium et dans Poppler.
Un typographe verra la différence avec un vrai gras, surtout sur
une police à empattements (troisième ligne) ; rien ne jure ni ne bouge.

### Ce que l'essai ne prouve pas

- Un seul logiciel producteur, trois polices, un PDFium plus récent
  (159.0.8149) que celui livré (8044) ; ni Acrobat, ni le corpus : les
  suites publiques n'étaient pas accessibles depuis le cloud. À refaire sur
  le corpus à l'ouverture du chantier.
- Cas à traiter ou à refuser en le disant : les polices de type 3, que le
  mode de rendu ne change pas ; une page scannée, où il n'y a pas de texte
  à épaissir ; un texte déjà gras ou déjà tracé ; un contenu que plusieurs
  pages partagent ; un PDF signé (avertissement de la v0.6.2).

### Un vrai gras, plus tard ?

Seulement si la police grasse de **la même famille** est déjà dans le
document ou sur l'ordinateur, a toutes les lettres et a le droit d'être
incorporée (champ `fsType` de la police), et si la ligne ne déborde pas.
Les polices de Windows peuvent être incorporées dans un document, mais pas
livrées avec 4YouPDF. Jamais de police de remplacement choisie en silence.

## Trois onglets

La barre de la v0.7.0 est déjà serrée avec les signets. Avec l'annotation,
elle se partage en trois onglets :

| Onglet | Outils |
|---|---|
| **Pages** | fusionner, découper, extraire, pivoter, supprimer |
| **Lire** | signets, recherche, calques, ajustement, plein écran |
| **Annoter** | surligner, souligner, barrer, note, dessiner, écrire, image de signature |

Ouvrir, annuler, refaire, enregistrer et imprimer restent visibles dans les
trois. L'onglet actif se voit autrement que par la couleur. Les onglets ne
remplacent pas les actions qui apparaissent sur une sélection (ADR 0004,
point 2) et n'ouvrent aucune fenêtre.

## Sources

Consultées le 2 janvier 2027.

- PDF Association, [corrections de la norme, chapitre 12](https://pdf-issues.pdfa.org/32000-2-2020/clause12.html) :
  `/AP` exigé, `/InkList` et `/Path`. Le texte complet de la norme n'a pas
  été relu ; les numéros d'articles sont à vérifier dans le brief.
- PDFium, [`cpdf_generateap.cpp`](https://pdfium.googlesource.com/pdfium.git/+/HEAD/core/fpdfdoc/cpdf_generateap.cpp) :
  apparences fabriquées quand elles manquent, `Multiply` pour le surlignage.
- Microsoft, [droits d'incorporation d'une police](https://learn.microsoft.com/en-us/typography/opentype/otspec170/os2ver0)
  et [questions sur les polices de Windows](https://learn.microsoft.com/typography/fonts/font-faq).
- Microsoft Edge, [réduire le retard de l'encre](https://blogs.windows.com/msedgedev/?p=24844).
- Ashampoo PDF Pro, [gras et italique](https://pdf.ashampoo.com/help/0674/en/bold_and_italics.html) :
  un éditeur du commerce simule aussi le gras quand la police n'en a pas.
