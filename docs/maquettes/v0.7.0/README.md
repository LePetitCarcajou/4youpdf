# Maquettes du nouveau visuel (rampe v0.7.0)

Approuvées par Martin le 27 décembre 2026 : « on part sur ton design ».
Ce sont des images de référence, pas du code : les sessions v0.7.0-A, B et C
(`docs/sessions/`) les réalisent dans `app/ui/`.

| Image | Écran | Ambiance |
|---|---|---|
| `clair-accueil.png` | accueil, sans document | claire, par défaut |
| `clair-pages.png` | grille des pages, deux pages sélectionnées | claire |
| `clair-lecture.png` | lecture d'une page, signets et vignettes | claire |
| `sombre-accueil.png`, `sombre-pages.png`, `sombre-lecture.png` | les mêmes | sombre, au choix |

Les images font 1200 × 760, un peu plus que la taille d'ouverture de la
fenêtre (1100 × 760). Elles ont été dessinées sous Linux : la police y est
celle du système de dessin, pas Segoe UI. Le document montré
(`guide-du-randonneur.pdf`) est inventé.

Martin a choisi les deux ambiances : la claire par défaut, la sombre au
choix de l'utilisateur. Il a précisé le 1er janvier 2027 que c'est une seule
interface : les mêmes fonctions aux mêmes places, et seules les couleurs
changent. Les trois images sombres ont donc été refaites le 2 janvier 2027
sur la disposition de la claire : chaque élément y a la même place et la
même taille. Les premières, aux boutons disposés autrement et aux titres en
Georgia, ne valent plus (elles restent dans l'historique Git).

## Ce que les maquettes fixent

- **Chaque bouton courant porte son nom**, avec son dessin à gauche du nom,
  dans les deux ambiances.
- **Aucun état par la couleur seule.** Une page sélectionnée a un cadre
  épais, une coche et son numéro en gras ; le signet de la page affichée a
  une barre et le mot « ici » ; la vignette affichée a un cadre épais et son
  numéro dans une pastille pleine ; un bouton enfoncé a un contour.
- **Pas de vert.** L'ambre reste l'accent, le rouge reste réservé au danger,
  l'ocre à l'avertissement (`docs/couleurs.md`). Le **bleu** entre comme
  seconde couleur, pour l'information : le bandeau d'un lien web.
- **« Vos fichiers restent sur cet ordinateur »** est écrit en permanence
  dans la barre d'état.
- **Aucune police ni image venue du réseau** : polices du système (Segoe UI
  sous Windows), dessins en SVG dans
  la page, icône de l'application.
- **Un logiciel de travail** : ni mascotte, ni dessin naïf.

## Ce que les maquettes montrent et qui n'est pas dans la rampe

- La carte **« Reprendre »** de l'accueil (documents récents), marquée
  « Bientôt » : c'est une fonction nouvelle, qui retient ce qui a été lu.
  Elle est au backlog (`docs/backlog-ui.md`, « Documents récents à
  l'accueil »). La session B ne la dessine pas.

## Ce que la rampe ajoute et que les maquettes ne montrent pas

- Le pincement au pavé tactile, que la barre d'état de la lecture nomme à
  côté de « Ctrl + molette » (session B).
- Le choix du thème (session C) et le bouton « Chercher une mise à jour »
  (session D).

## Ce que les maquettes ne montrent pas et qui reste

Les maquettes ne retirent rien. Restent, même s'ils n'y figurent pas :
Annuler, Refaire et Enregistrer sous… pendant la lecture ; le `×` au survol
d'une vignette ; le menu du clic droit ; le marqueur d'insertion d'une page
glissée ; les bandeaux (fichier réparé, mot de passe, erreur, fusion,
découpage) ; l'état du rendu dans la barre d'état ; tous les raccourcis.

## Couleurs des maquettes

Valeurs de départ pour le premier bloc de `app/ui/styles.css`. Les sessions
recalculent les contrastes (4,5 : 1 pour un texte, 3 : 1 pour un contour
porteur de sens) et ajustent une valeur qui n'y serait pas.

| Emploi | Claire | Sombre |
|---|---|---|
| fond de la fenêtre | `#f8f3ec` | `#1f1b18` |
| barres, boutons, cartes | `#ffffff` | `#2b2622` |
| bordures | `#e0d7cb` | `#574d43` |
| texte | `#1d1d1f` | `#f5efe7` |
| texte discret | `#5a5d64` | `#c6bcaf` |
| accent (fond plein, cadre épais) | `#b6540b` | `#f0a04f` |
| texte sur l'accent | `#ffffff` | `#1f1408` |
| texte d'accent | `#92400e` | `#f6b877` |
| fond doux d'accent (sélection, accueil) | `#fdf1e3` | `#3b2c1e` |
| texte sur le fond doux | `#8a3c0c` | `#f8c690` |
| fond autour de la page lue | `#ebe3d7` | `#141110` |
| bleu d'information | `#1f5fa8` | `#9cc8ff` |
| fond doux bleu | `#e6f0fb` | `#1e2f45` |
| texte sur le bleu plein | `#ffffff` | `#0d1b2e` |
| page d'un PDF | `#ffffff` | `#ffffff` |

Dans les deux ambiances : coins arrondis de 12 px (16 pour une carte),
boutons de 44 px de haut.

## Refaire les images

Le générateur des maquettes (`gen.py`, un script Python jetable) est dans
les fichiers du projet Claude, dossier `maquettes-fable/` ; les images
sombres viennent de `gen-sombre-meme-place.py`. Ils ne sont pas dans
le dépôt : la référence, ce sont ces images et ce fichier.
