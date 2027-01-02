# Couleurs de l'interface

Les couleurs de l'application sont en tête de `app/ui/styles.css`, en deux
blocs `:root` : changer une couleur, c'est changer une ligne du premier ;
changer l'emploi d'une couleur, une ligne du second.

## Pourquoi l'ambre, et pas le rouge

Le PDF est une catégorie rouge : Acrobat, iLovePDF, Smallpdf, Foxit. En
rouge, 4YouPDF se perdrait parmi eux, jusque dans la barre des tâches. Il
prend donc un accent ambre sur des surfaces couleur sable : la livrée du
carcajou, l'animal du
pseudo du dépôt, qui ouvre ce que les autres ne peuvent pas ouvrir. C'est la
promesse du noyau.

Le rouge ne sert qu'au danger : une ouverture qui échoue, un numéro de page
qui ne mène nulle part, le × qui supprimerait la vignette survolée, une page
que le moteur n'a pas rendue. Un fichier réparé, chiffré ou protégé par un
mot de passe, même refusé, n'est pas un danger : son bandeau est ocre, celui
de l'avertissement.

L'icône a suivi le 15 septembre 2026, après la palette :
`app/icons/icon.svg` ne porte plus le « 4Y » sur le bleu d'avant, mais une
feuille de papier ambre déchirée par trois coups de griffe, le carcajou
(`app/README.md`, « Version, signature, icônes »). Ses couleurs sont les
siennes et ne sont pas des rôles : `#bb5213` pour le papier, `#26211e` pour
le fond, à ΔE00 2,2 et 2,5 des couleurs brutes les plus proches
(`--ambre-550` `#b6540b`, et `#2a2723`, le brun de la palette d'avant la
v0.7.0). La règle du bloc unique,
plus bas, ne porte que sur `app/ui/styles.css`.

## Pourquoi un bleu à côté de l'ambre

Depuis la v0.7.0 (maquettes de `docs/maquettes/v0.7.0/`), l'ambre dit « ce
sur quoi vous agissez » : bouton principal, page sélectionnée, bouton
enfoncé. Un bandeau d'information ambre se confondait avec eux, et avec
l'ocre de l'avertissement, son voisin. Le bleu dit « à savoir » : adresse
d'un lien, réglage d'un découpage ou d'une fusion, rappel. Il reste distinct
de l'ambre pour qui distingue mal le rouge du vert.

## Aucun état par la couleur seule

Martin distingue mal l'ambre du vert : il n'y a pas de vert dans
l'interface, et une forme, un mot ou une coche accompagne chaque couleur.

| État | Ce qui le dit sans la couleur |
|---|---|
| page sélectionnée | coche dans un disque, cadre épais, numéro en gras ; la barre de sélection dit combien et lesquelles |
| aucune sélection | cercle vide, « Aucune page sélectionnée », boutons inactifs |
| vignette de la page lue | cadre épais, numéro dans une pastille pleine |
| bouton enfoncé | contour épais |
| bandeau | `i`, `!` ou `×` dans un disque : information, avertissement, erreur |
| document modifié | le mot « modifié » sous son nom |
| clavier | anneau de 3 px, détaché de l'élément |

## Deux niveaux

1. **Les couleurs brutes**, premier bloc : `--ambre-550: #b6540b`. Chacune
   est nommée par sa teinte et son niveau, qui vaut 1000 − 10 × L* (clarté
   CIELAB) arrondi à la cinquantaine : `050` est presque blanc, `900`
   presque noir. `--blanc` et `--noir` n'ont pas de niveau.
2. **Les rôles**, second bloc : `--accent: var(--ambre-550)`. Un rôle ne
   fait que nommer une couleur brute.
3. **Les règles de mise en forme** n'emploient que les rôles. Un emploi
   translucide mélange un rôle avec `transparent` :
   `color-mix(in srgb, var(--shadow) 25%, transparent)`, que comprennent
   Chromium depuis la version 111 et Safari depuis la 16.2.

**La règle** : aucun code hexadécimal, `rgb()` ou `rgba()` hors du premier
bloc, ni nom de couleur comme `white`. Hors des deux blocs ne restent que
les mots-clés `transparent` et `currentColor`. La commande

    grep -niE "#[0-9a-f]{3,8}\b|rgba?\(" app/ui/styles.css

ne doit trouver que des lignes du premier bloc. Aucun outil ne le vérifie
encore (`docs/backlog-technique.md`).

## Rôles

| Rôle | Couleur brute | Valeur | Emploi |
|---|---|---|---|
| `--accent` | `--ambre-550` | `#b6540b` | fond du bouton principal, de la coche et de la pastille ; cadre d'une page sélectionnée ou lue ; bordure d'un bouton survolé ou enfoncé ; marqueur d'insertion ; cadre du dépôt de fichier |
| `--accent-strong` | `--ambre-600` | `#92400e` | texte d'accent sur `--surface` : le lien de l'écran sans document |
| `--accent-soft` | `--ambre-050` | `#fdf1e3` | fond de la barre de sélection et d'une page sélectionnée, du bouton enfoncé, de l'élément survolé du menu et des signets ; dépôt de fichier, à 85 % |
| `--accent-soft-ink` | `--ambre-650` | `#8a3c0c` | texte sur `--accent-soft` |
| `--accent-ink` | `--blanc` | `#ffffff` | texte sur un fond plein : accent, danger, avertissement |
| `--surface` | `--sable-050` | `#f8f3ec` | fond de la fenêtre |
| `--surface-raised` | `--blanc` | `#ffffff` | barres, boutons, vignettes, champs, menu contextuel |
| `--surface-sunken` | `--sable-100` | `#ebe3d7` | fond de la vue d'une page, autour de la page |
| `--sunken-ink` | `--gris-900` | `#1d1d1f` | texte et flèches de la vue ; à 75 % l'indication des touches, à 8 et 20 % le fond des flèches |
| `--sunken-danger` | `--rouge-600` | `#b3261e` | explication d'un numéro de page refusé |
| `--paper` | `--blanc` | `#ffffff` | une page de PDF avant son image, blanche dans tous les thèmes |
| `--paper-muted` | `--gris-600` | `#5a5d64` | texte d'attente sur cette page |
| `--text` | `--gris-900` | `#1d1d1f` | texte courant |
| `--text-muted` | `--gris-600` | `#5a5d64` | texte discret |
| `--border` | `--sable-150` | `#e0d7cb` | bordures des boutons, des barres et des vignettes, séparateurs |
| `--border-strong` | `--gris-900` | `#1d1d1f` | bord du bouton Supprimer |
| `--field-border` | `--gris-450` | `#82827e` | bord des champs de texte, cercle vide de la barre de sélection, cadre de l'écran sans document |
| `--focus` | `--gris-900` | `#1d1d1f` | anneau de ce qui a le clavier |
| `--info` | `--bleu-600` | `#1f5fa8` | texte et disque du bandeau d'information |
| `--info-soft` | `--bleu-050` | `#e6f0fb` | fond du bandeau d'information |
| `--info-ink` | `--blanc` | `#ffffff` | signe sur le disque bleu |
| `--danger` | `--rouge-600` | `#b3261e` | texte et disque du bandeau d'erreur, × survolé d'une vignette, champ refusé, page non rendue |
| `--danger-soft` | `--rouge-100` | `#f9dedc` | fond du bandeau d'erreur |
| `--warning` | `--ocre-600` | `#8a5a00` | texte et disque du bandeau d'avertissement |
| `--warning-soft` | `--ocre-050` | `#faebb5` | fond du bandeau d'avertissement |
| `--shadow` | `--noir` | `#000000` | ombres, à 15 et 25 % |

`--success`, sans emploi, et son vert ont été retirés.

## Anneau de focus

Une règle générale, `:focus-visible` : 3 px de `--focus`, écartés de 2 px.
Trois exceptions : 4 px d'écart autour d'une vignette, hors de son cadre
épais ; l'anneau à l'intérieur de sa ligne dans la liste des signets, qui
rognerait le reste ; aucun anneau autour de la vue d'une page entière.
L'écart laisse voir le fond : l'anneau se
lit autour d'un bouton plein comme d'un bouton blanc. Une vignette cliquée à
la souris ne le montre pas ; la première touche le fait paraître.

## Thème sombre

Il est prévu à la session v0.7.0-C, au choix de l'utilisateur : même
disposition, autres couleurs. Ses couleurs brutes s'ajouteront au premier
bloc, et un seul bloc réassignera les rôles et `color-scheme`, sans toucher à
une règle de mise en forme. Restent au moteur web, hors des rôles : la
sélection de texte dans les champs et les barres de défilement.

À trancher alors : `--danger` sert aussi de texte sur `--paper`, qui reste
blanc (page non rendue).

## Contrastes

Recalculés le 2 janvier 2027 selon WCAG 2.1 : 4,5 : 1 pour du texte, 3 : 1
pour un contour ou un dessin porteur de sens.

| Paire | Rapport |
|---|---|
| `--text` sur `--surface` | 15,25 |
| `--text-muted` sur `--surface-raised`, `--surface`, `--surface-sunken` | 6,59 ; 5,97 ; 5,18 |
| `--accent-ink` sur `--accent` | 4,93 |
| `--accent-strong` sur `--surface` | 6,42 |
| `--accent-soft-ink` sur `--accent-soft` | 6,91 |
| `--info` sur `--info-soft` ; `--info-ink` sur `--info` | 5,59 ; 6,44 |
| `--danger` sur `--danger-soft`, `--info-soft`, `--surface-sunken` | 5,14 ; 5,67 ; 5,14 |
| `--warning` sur `--warning-soft` | 4,97 |
| contour `--accent` sur `--surface`, `--accent-soft`, `--surface-sunken` | 4,46 ; 4,43 ; 3,87 |
| contour `--field-border` sur `--info-soft`, `--warning-soft`, `--surface-sunken` | 3,35 ; 3,24 ; 3,03 |
| anneau `--focus` sur `--surface-sunken` ; contre `--accent` | 13,22 ; 3,42 |

`--accent` n'est donc pas un texte sur `--surface` ni sur `--accent-soft`
(moins de 4,5) : `--accent-strong` et `--accent-soft-ink` sont là pour cela.
Reste sous le seuil `--border` (1,42 sur blanc), bord d'un bouton que son
dessin et son nom désignent déjà (`docs/backlog-ui.md`).
