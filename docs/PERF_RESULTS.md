# Mesures

PC de test, 22/12/2026, version finale (`--release`). Un relevé par programme lancé, après 4 s d'attente.

| Programme | Jeu de travail privé | Mémoire validée | Taille sur disque |
|---|---|---|---|
| Guardian, en attente | 672 à 712 Ko | 1 056 à 1 108 Ko | 380 Ko |
| Dock seul, 11 applications | 9,1 à 9,5 Mo | 12,0 à 12,8 Mo | 565 Ko |
| Dock, grille ouverte | 28,6 Mo | 32,3 Mo | – |
| Dock, après usage de la grille | 17,3 à 18,5 Mo | 20,9 à 22,0 Mo | – |

La grille coûte bien plus que les 3 Mo prévus dans `FEATURES.md` : l'image plein écran pèse 8 Mo à elle seule. Après fermeture, environ 8 Mo restent réservés par Windows ; la valeur ne bouge plus entre la première et la sixième ouverture. Ouverture : première image en 93 ms environ, les 35 icônes en 570 ms ; une image de défilement se dessine en 4 ms (hors envoi à l'écran). Mesuré avant le passage du fond à demi-taille.

Dock au repos et effacé : 0 ms de processeur sur 15 s (sous la précision du compteur). Survol simulé en continu pendant 5 s, 319 mouvements : environ 21 % d'un cœur. Mémoire de la carte graphique et fluidité : non mesurées.

Le Guardian tient 1 Mo en jeu de travail privé, mais le dépasse d'environ 3 à 8 % en mémoire validée. À réduire si possible. Les conditions de la mesure officielle (10 min d'usage puis 5 min d'inactivité) ne sont pas encore appliquées.

## Lucarne complet, 22/12/2026

Relevés courts, pendant les essais. Mémoire privée active / réservée.

| Situation | Mémoire | Un cœur |
|---|---|---|
| Démarrage, widgets visibles | 13,1 / 16,5 Mo | 2,0 % |
| Musique, île et visualiseur | 16,1 / 19,4 Mo | 25 % |
| Réglages ouverts | 19,2 / 22,8 Mo | non mesuré |
| Grille ouverte (le plus haut relevé) | 33,9 / 38,2 Mo | non mesuré |
| Après la grille | 22,9 / 27,2 Mo | 1,7 % |

Le gardien ne tournait pas : compter environ 1 Mo de plus si la barre Windows est masquée. Tout ouvrir en même temps, une photo dans son widget et l'usage prolongé ne sont pas mesurés. `lucarne.exe` pèse environ 1,4 Mo.

### Après l'affinage du dessin, 22/12/2026

| Situation | Mémoire active / réservée | Un cœur |
|---|---|---|
| Au repos, fenêtre agrandie devant | 10,1 / 14,1 Mo | 0 % |
| Musique, visualiseur 1920 × 1080, scène Silos, réglage 60 images/s | 18,4 / 21,9 Mo | 32 % |

Le gardien ajoute environ 0,6 / 1 Mo. Temps de dessin par image en 1920 × 1080, sans l'envoi à l'écran : de 0,2 ms (Étang) à 14,9 ms (Puits). Les scènes Puits, Voiles et Strates coûteront donc plus que 32 %. Grille non remesurée.

Style version 3, musique et scène Silos à 60 images/s : 19,1 / 22,1 Mo, 36 % d'un cœur (relevé de 6 s).

## Visualiseur « Marée » sur le fond d'écran (22 décembre 2026)
Musique, 60 images par seconde, 1920 x 1080, mesure de 6 s : 27,6 Mo privés actifs, 30,7 Mo réservés, environ 14 % d'un cœur. Première version, avant optimisation : 77 %.
Temps de calcul seul par image, sur 60 images : 1,6 à 14,4 ms selon la scène ; les plus lourdes sont Puits et Fumée.

## Avec les outils de la barre des tâches (22 décembre 2026)

Au repos, sur 4 secondes : lucarne 13,4 Mo actifs, 0 % d'un cœur ; guardian 0,7 Mo.

## Version 1.0.0 (22 décembre 2026)

Scène « Marée », 1920 x 1080, 600 images, calcul seul sans l'envoi à l'écran : 6,60 ms par image avant, 4,55 ms après (−31 %), images identiques.
Version installée, sans musique, relevés de 5 et 6 s : lucarne 9,9 à 10,7 Mo actifs (13,9 à 15,3 Mo réservés), 0 à 1,3 % d'un cœur ; guardian 0,7 Mo. Pas remesuré pendant la musique.
Taille : lucarne.exe 1,64 Mo, guardian.exe 0,45 Mo, installateur 2,77 Mo.
