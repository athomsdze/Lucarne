# Système de design — version 3, sobre

Demandée par l'auteur le 22/12/2026 : la version 2 lui paraissait enfantine. Affichée sur son PC, à valider. Elle remplace les passages contraires de la version 2, gardée plus bas.

## Ce qui a changé
- **Surfaces** : graphite neutre `#111113` à 86 % (panneaux 95 %), sans dominante ni reflet en biais. Clair : `#F8F8F6`. Filet d'un pixel à 9–17 %.
- **Couleur** : blanc cassé `#F0F0EE` pour tout, ambre `#E8A65C` réservé aux petits signes (trotteuse, jour en cours, appli active, repère de lecture). Un bouton actif est blanc à texte sombre.
- **Rayons** : panneau et widget 14, contrôles 6 à 9, dock 14 %  de l'icône + 9.
- **Texte** : grands chiffres en trait fin, titres de widgets petits et discrets, gras réservé à l'information.
- **Dessins** : météo au trait, cadran gradué, anneau fin, jauges de 2 px, plus d'onde décorative.
- **Dock** : pas d'heure si la barre du haut la montre déjà. Tailles de départ : icône 40, zoom 1,2.
- **Boule à neige** : redessinée en gris et retirée de la disposition de départ.
- **Visualiseur** : Silos à barres fines, Fil en ruban de brins fins.

Inspiration étudiée sur les images publiques de Familiar : retenue des couleurs et finesse des traits. Aucun élément recopié.

---
# Système de design — version 2, validée

Direction validée par l'auteur le 22/12/2026 (« Oui, on part dessus »). Les maquettes ont été retirées une fois le vrai programme livré. Il n'a pas précisé de réglages : les valeurs par défaut sont celles affichées par la page, et tout reste modifiable. Tout écart visible doit être approuvé.

Encore ouvert : le nom, et les animations (suivre Windows ou réglage propre).

## Principes
1. Le bureau reste calme : rien ne bouge sans raison.
2. Un seul accent à la fois, réservé à l'état actif.
3. Le texte reste lisible sur n'importe quel fond d'écran.
4. Chaque effet a un coût mémoire connu.

## Réglages par défaut
Fond Lames, verre Cristal, mode sombre, accent Windows, dock flottant en bas, barre transparente, réduction Genie. Autres fonds : Soie, Horizon, ou image personnelle.

## Couleurs

| Rôle | Sombre | Clair |
|---|---|---|
| Fond des fenêtres | `#090A0E` | `#E8EBF1` |
| Surface | `#15171E` | `#FFFFFF` |
| Texte | `#F5F7FB` | `#14171F` |
| Texte secondaire | `#A4ABBA` | `#555D6E` |
| Alerte | `#FF8A7A` | `#B3261E` |

**Accent** : celui de Windows, `#4A51A8`, éclairci ou assombri jusqu'à un contraste de 4,6:1. **Contraste minimal** : 4,5:1 pour le texte, 3:1 pour les contrôles, calculé.

## Verre
Le verre est simulé : fond d'écran réduit, flouté et teinté, calculé une fois puis gardé. Il ne montre pas les fenêtres situées derrière.

| Style | Flou | Saturation | Teinte sombre | Teinte claire | Contour |
|---|---|---|---|---|---|
| **Cristal** (défaut) | 22 px | 185 % | `16,19,29` à 40 % (widgets 50 %) | blanc à 44 % (widgets 58 %) | Liseré lumineux en biais |
| Fumé | 34 px | 140 % | `9,10,14` à 72 % | `247,248,251` à 84 % | Fin et discret |
| Halo | 22 px | 185 % | Dégradé d'accent, 24 à 38 % | Dégradé d'accent, 24 % | Liseré d'accent |
| Plein | 0 | – | opaque | opaque | Trait simple |

« Plein » est le quatrième style demandé : c'est aussi le repli économe et celui du contraste élevé. Il n'est pas dans la maquette, donc à montrer avec le vrai dock.

## Texte
Segoe UI Variable, repli Segoe UI. Tailles/interlignes : 12/16, 14/20, 18/24, 20/28, 28/36, 40/52. Horloge grande taille : 68/92. Graisses 400 et 600. Chiffres à largeur fixe pour les heures et mesures. Jamais moins de 12 px.

## Espacements et rayons
- Pas de 4 px : 4, 8, 12, 16, 24, 32.
- Rayons : contrôle 9, panneau 24 à 30, widget 26, dock = 27 % de l'icône + 14 px, dock collé au bord arrondi d'un seul côté.
- Ombre : décalage 20, flou 50, noir 60 % en sombre, bleu gris 38 % en clair.

## Dimensions à 100 %

| Élément | Taille |
|---|---|
| Icône du dock | 54 px, réglable de 36 à 72 |
| Grossissement | ×1,6, réglable |
| Écart entre icônes | 10 px |
| Marge du dock flottant | 14 px |
| Météo / heure dans le dock | 148 / 112 px, masquées si le dock est vertical |
| Barre supérieure | 36 px |
| Île, pastille / étendue | 250 × 36 / 440 × 196 |
| Widget S / M / L | 168×168 / 352×168 / 352×352 |
| Cible de clic minimale | 32 px |

## Grossissement du dock
Pour une distance `d` entre le curseur et le centre de l'icône, et une portée `r` de 2,6 fois (icône + écart) :

`échelle = 1 + (max − 1) × (1 + cos(π × d / r)) / 2` si `d < r`, sinon `1`.

La courbe est continue et sans à-coup aux extrémités.

## Animations

| Mouvement | Durée | Courbe |
|---|---|---|
| Survol, changement de couleur | 83 ms | Linéaire |
| Entrée d'un panneau | 250 ms | `(0,0,0,1)` |
| Déplacement | 250 ms | `(0.55,0.55,0,1)` |
| Sortie | 167 ms | `(1,0,1,1)` + fondu |
| Île, dépliage | 333 ms | `(0,0,0,1)` |
| Rebond au lancement | 600 ms, 5 s au plus | Parabole, hauteur 14 px |
| Genie | 300 ms | Deux phases : resserrement 0–50 %, glissement 40–100 % |
| Aspiration / échelle | 220 / 167 ms | `(1,0,1,1)` |

« Réduire les animations » remplace tout déplacement par un fondu de 83 ms et désactive grossissement, rebond et particules.

## Île : quatre reflets originaux
**Étain** (gris métallique), **Écho** (accent), **Pochette** (deux couleurs de l'album), **Boréale** (dégradé lent, immobile au repos).

## Visualiseur : douze scènes
Silos (barres), Rosace (radial), Fil (onde), Pollen (particules), Puits (tunnel), Étang (ondulations), Fumée (bruit fluide), Strates (spectrogramme), Satellites (orbites), Voiles (aurore), Balises (constellation).

**Huit palettes** : Braise, Lagune, Mousse, Prune, Sable, Néon doux, Encre, Aube ; plus Personnalisée et Accent.

## Profils d'exemple
Atelier (sobre, travail), Veillée (sombre, musique), Matinée (clair, agenda), Escale (coloré, photos).

## Icônes et logo
Trait de 1,5 px, bouts arrondis, grille de 20 px, tracés originaux. Les icônes d'applications sont celles déjà installées sur le PC, lues à l'exécution et jamais distribuées avec le produit. Le nom et le logo seront proposés avec les maquettes.

## Application sans icône
Tuile arrondie, dégradé dont la teinte vient du nom, initiale blanche au centre.
