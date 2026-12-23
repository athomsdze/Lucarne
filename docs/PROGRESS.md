# Avancement

Version complète de Lucarne lancée sur le PC de test le 22/12/2026, à côté de la barre Windows. Premiers retours traités le même jour : barre vraiment cachée, épingles de Windows, dessin plus fin, puis style version 3 plus sobre, à valider.

## Fait
- Phases 0 et 1 : recherche, maquettes version 2 validées, architecture, gardien et restauration.
- Dock : zoom, ordre, épingles, menu, grille avec recherche, aperçus, météo, effets Genie, Aspiration et Échelle, message quand une application est installée.
- Barre du haut, île musicale, centre de contrôle, recherche Alt+Espace (applications, calculs, conversions, rappels, minuteur, météo).
- 12 widgets en trois tailles, visualiseur à 12 scènes et 9 palettes, trois fonds d'écran, quatre profils, réglages en huit pages.
- Secours : gardien, Ctrl+Alt+Q, `--restore-system`. Installateur et désinstallateur par utilisateur.

## Vérifié en vrai (clics simulés)
- 51 tests automatiques, clippy sans message.
- Recherche et calcul, météo de Paris (ville retirée ensuite), centre de contrôle, changements de verre, mode, couleur, taille et profil, minuteur, grille ouverte puis fermée.
- Air d'essai : île, widget Lecture, pause, visualiseur derrière les icônes et en plein écran.
- Effet Genie avec une fenêtre d'essai : images capturées. Il commence environ 0,1 s après la réduction quand elle ne vient pas du dock.
- Arrêt normal et arrêt brutal : la place de la barre du haut est rendue. Barre Windows à l'état 0 avant et après.
- Installateur puis désinstallateur, dans un dossier d'essai, réglages gardés.

- Barre Windows masquée avec l'accord de l'auteur : rétablie en 42 ms après un arrêt brutal, Lucarne relancé au bout de 15 s, un seul gardien ; rétablie aussi par Ctrl+Alt+Q, sans relance. Laissée visible après l'essai.
- Barre Windows cachée pour de bon : souris en bas à trois endroits et touche Windows, elle ne revient pas. Rétablie en 37 ms environ après un arrêt brutal, puis Lucarne relancé et barre recachée ; rétablie par le bouton des réglages, par l'arrêt normal et par `--restore-system` pendant que Lucarne tourne.
- Épingles reprises de Windows, même ordre : Brave, Explorateur, Discord. Dock qui revient au bas de l'écran devant une fenêtre agrandie.
- Visualiseur en 1920 × 1080 derrière les icônes.

## Vérifié seulement sur image
- Widgets en moyen et grand, autres scènes, message de nouvelle application, sections des réglages.

## Pas vérifié
- Épingle ajoutée ou retirée dans Windows pendant que Lucarne tourne, épingle d'une application du Store (logique testée, pas l'usage réel) ; Ctrl+Alt+Q avec la nouvelle méthode de masquage ; Genie en 150 bandes.
- Barre masquée : redémarrage de l'Explorateur, arrêt de Windows, longue durée.
- Jeu en plein écran, plusieurs fenêtres d'une application, vrai installateur d'application, sites et lecteurs de musique réels, calendrier `.ics`, dossier de photos, changement de fond, curseurs du son et de la luminosité, glisser les widgets, lancement avec Windows, redémarrage de l'Explorateur, longue durée, fluidité ressentie.

## Pas fait
Voir `LIMITATIONS.md`.

## Commandes
- Tests : `.\tools\cargo.ps1 test --locked --workspace`
- Installateur : `.\tools\setup.ps1`, qui crée `dist\Lucarne-Setup.exe`
- Mesure : `.\tools\measure.ps1`

- Réglages déplaçables à la souris par toute zone vide ; l'emplacement est repris à la réouverture, jusqu'à la fermeture de Lucarne.

## Île, visualiseur, météo, saisie sur le bureau et nettoyage (22 décembre 2026)
- Le visualiseur garde le fond d'écran et apparaît en fondu. Nouvelle scène « Marée », couleurs de la pochette.
- Île : pochette avec anneau d'avancement, spectre du son réel, onde cliquable, fond tiré de la pochette.
- Météo : « Choisir ma ville » ouvre une recherche de villes avec région et pays.
- Écrire sur le bureau vide ouvre la recherche ; rien n'est pris dans une application.
- Widget « Nettoyage du PC » : analyser, nettoyer, confirmer.
- Vérifié en vrai : fond inchangé pendant la musique, saisie sur le bureau, lettres rendues dans une appli et pendant un renommage d'icône, recherche d'une ville, analyse du PC en lecture seule.
- Nettoyage essayé seulement sur de faux dossiers. Jamais lancé sur les vrais fichiers.

## Image de l'île et plein écran (22 décembre 2026)
Vérifié avec des fenêtres d'essai : plein écran sans titre, plein écran depuis une fenêtre agrandie, retour de la barre ensuite, image prise dans une vidéo d'essai, icône à défaut. Non vérifié : un vrai jeu, Stream Tube en lecture.

## Fonctions de la barre des tâches, temps de lecture et minuteur libre (22 décembre 2026)

- Clic droit sur une zone libre du dock ou sur la barre du haut : gestionnaire des tâches, bureau, vue des tâches, paramètres, outils, veille et arrêt (avec confirmation), barre de Windows montrée 15 secondes.
- Clic droit sur une application : éléments récents, exécuter en administrateur (demande de Windows), fin de tâche (avec confirmation). Maj + clic : nouvelle fenêtre. Repère orange quand une application appelle.
- Île et widget Lecture : temps toujours affiché, compté par Lucarne quand l'application ne le donne pas.
- Minuteur : −5, −1, +1, +5 minutes, de 1 à 600, même pendant le décompte ; « minuteur 1h30 » dans la recherche.
- Plein écran : détecté aussi quand une petite fenêtre est devant, avec deux pixels de tolérance, et revérifié après chaque changement de fenêtre.

Essayé en vrai : film d'essai avec fenêtre devant, navigateur en plein écran, les menus, la barre de Windows montrée puis recachée. Pas essayé : vrai jeu, arrêt, veille, fin de tâche, mode administrateur, repère orange.

## Temps réel et flèche (22 décembre 2026)

Essayé en vrai avec Stream Tube : temps et durée égaux à ceux du lecteur, retour au début suivi, mais trop lent et faux au départ ; corrigé, puis rejoué sur cinq images de cette lecture (quatre temps justes, le cinquième sans temps lisible). La correction n'a pas encore été revue en vraie lecture. Pas essayé : clics sur la flèche et sur la croix.

## Détection sans pause (22 décembre 2026)

L'animation de l'île relançait la minuterie d'une seconde 20 fois par seconde : le relevé n'arrivait jamais pendant la lecture. Il n'est plus relancé tant qu'il est attendu. Essayé en vrai avec Stream Tube, Lucarne ouvert en pleine lecture et sans pause : miniature trouvée, puis temps à une seconde près (0:14 contre 0:15, puis 0:18 des deux côtés).

## Version 1.0.0 (22 décembre 2026)

Retirés : maquettes, image d'essai, anciens scripts d'installation, une fonction jamais utilisée. Relus : tout `sys-windows` sauf `media`, `web`, `wic`, `capture`, `history` et `appbar` pendant cette passe, le démarrage, les minuteries, le visualiseur, les réglages.

Essayé en vrai dans un profil d'essai : première installation, mise à jour par-dessus, installation par la fenêtre avec Lucarne ouvert et barre Windows cachée (réglages et fond d'écran repris), désinstallation avec et sans les réglages (barre Windows et fond d'avant revenus, aucun fichier restant). Pas essayé : installation dans le vrai profil de l'auteur, lancement avec Windows après un redémarrage du PC.

## Version 1.0.1 (22 décembre 2026)

- Île : une lecture sans titre est ignorée, une application fermée la retire (un signal était perdu), et une pause la cache au bout d'une minute.
- Dock : bouton de marche et d'arrêt. Mises à jour automatiques signées. L'installateur relance toujours Lucarne sans droits administrateur.
- Vérifié : tests automatiques, dont signature, fichier modifié et numéro maquillé ; menu et réglage sur image. Pas essayé en vrai : fermeture de Brave, chaque choix d'arrêt, mise à jour automatique complète.

## Version 1.0.2 (22 décembre 2026)

- Île : le curseur du son se redessine aussitôt, la molette règle le volume, et la sortie audio est rouverte si elle ne répond plus.
- Dock : une icône qui n'existe qu'en petit est agrandie au lieu de rester minuscule dans un cadre.
- Vérifié : clics sur le curseur (hors écran), volume réel de Windows baissé de 3 % puis remis, icône du dock sur image. Molette pas essayée en vrai.

## Version 1.0.3 (22 décembre 2026)

- Île : le curseur, la molette et le bouton muet règlent le son de l'application qui joue, plus celui de tout le PC (qui reste dans le centre de contrôle).
- La mise à jour automatique de 1.0.1 vers 1.0.2 a fonctionné en vrai.

## Version 1.0.4 (22 décembre 2026)

- Île : deux curseurs nommés, « Appli » (ce qui joue) et « PC » (tout Windows). La molette règle le PC.

## Version 1.0.5 (23 décembre 2026)

- Dock : Windows le laissait derrière une fenêtre agrandie. Il repasse devant, et revient quand la souris touche le bas de l'écran, sur toute la largeur. Rien ne bouge en plein écran.
- Mises à jour téléchargées depuis GitHub.
- Essayé en vrai avec la souris : fenêtre agrandie (milieu et coin), plein écran, puis retour.

## Version 1.0.6 (23 décembre 2026)

- Même programme que la 1.0.5, publié pour essayer la mise à jour par GitHub.

## Version 1.1.0 (23 décembre 2026)

- Widgets Mails (Gmail) et Drive (Google), trois tailles, plusieurs comptes mêlés ou un par un, page Comptes dans les réglages.
- Vérifié : tests automatiques (réponses de Google, coffre chiffré, retour du navigateur, intrus) et images. Pas encore essayé avec un vrai compte Google.

## Version 1.2.0 (23 décembre 2026)

- Fenêtre Mails : dossiers, recherche, lecture complète, pièces jointes, réponse, transfert, écriture, favoris, archive, corbeille, annulation.
- Fenêtre Drive : glisser-déposer avec choix du dossier, aperçu, téléchargement, déplacement, nouveau nom, favoris, corbeille, lien.
- Widgets : molette, boutons favori et corbeille au survol, dépôt de fichiers sur Drive, message à l'arrivée d'un mail.
- Vérifié : tests automatiques, vraies fenêtres avec des données inventées, vrai glisser-déposer depuis l'Explorateur. Pas encore essayé avec un vrai compte Google.

## Version 1.3.0

- Widget Drive refait : recherche tapée dans le widget, zone de dépôt, derniers dossiers, place utilisée et place libre.
- Pendant un glisser-déposer, une case par dossier ; l'envoi se fait dans le widget, avec sa progression et un bouton d'arrêt.
- Vérifié : tests automatiques, vraie saisie au clavier et vrai glisser-déposer depuis l'Explorateur, avec des comptes inventés.
- Optimisations : relevé Gmail en une demande quand la boîte n'a pas changé, photos décodées hors du fil d'affichage, éléments hors écran non dessinés dans les grandes fenêtres, mémoire des aperçus rendue à la fermeture.
- Corrections : messages gardés tant que la page s'ouvre, fenêtre figée qui ne bloque plus Lucarne, longues listes de fichiers lâchées sur le widget.

## Version 1.3.1

- L'installateur ne contient plus les chemins du PC qui le fabrique ; la publication s'arrête s'ils reviennent.

## Version 1.4.0

- Widget Mails : bouton de recherche dans tous les comptes, résultats dans le widget, à toutes les tailles.

## Version 1.4.1

- Widget Mails : bouton pour recharger tout de suite, sans attendre le relevé des trois minutes.
