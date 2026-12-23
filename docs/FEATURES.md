# Fonctions

**Sources** : P = demandé dans le prompt ; F = Familiar ; M = Muelle ; Z = Azr ; W = Wallpaper Engine ; L = Lively ; R = Rainmeter ; S = Seelen UI ; O = ObjectDock ; N = Poni. Liens dans [RESEARCH.md](RESEARCH.md).

**Mémoire** : estimations en Mo, calculées ou supposées. **Aucune n'est mesurée.** « 0* » : inclus dans la base du module. « T » : temporaire, libéré ensuite.

## Budget estimé (pire cas)

| Poste | Mo |
|---|---|
| Base du programme (Windows, texte, rendu, réglages) | 8 |
| Dock, icônes, barre, île | 7 |
| Musique en cours (GSMTC) et pochette | 3 |
| Widgets affichés | 6 |
| Cache d'images (plafond) | 6 |
| Audio et visualiseur 640×360 | 4 |
| Recherche ou grille ouverte | 5 |
| Guardian | 1 |
| **Total estimé** | **40** |
| Marge | 10 |

Le plafond s'applique au jeu de travail privé **et**, séparément, à la mémoire validée. La seconde est la plus difficile à tenir.

## 1. Dock

| N° | Fonction | Source | Technique | Mo | Critère d'acceptation |
|---|---|---|---|---|---|
| D1 | Applications épinglées et ouvertes | P | `EnumWindows` + filtre « cloaked » et outils | 1 | Mêmes applications que la barre Windows |
| D2 | Témoins d'exécution | P | `SetWinEventHook` hors contexte | 0* | À jour en moins de 200 ms |
| D3 | Réordonner, retirer en tirant | P | Souris, ordre enregistré | 0* | L'ordre survit au redémarrage |
| D1b | **Toute application installée plus tard** (demande de l'auteur, 22/12/2026) | P | Liste `shell:AppsFolder` relue quand Windows signale un changement, aucune liste fixe ; icône par `IShellItemImageFactory` | à mesurer | Une application installée apparaît dans la grille et la recherche sans redémarrage et peut être épinglée ; une application ouverte mais non épinglée apparaît dans le dock ; sans icône, une tuile avec initiale est fabriquée ; désinstallée, elle disparaît proprement |
| D4 | Déposer un fichier sur une icône | P | `IDropTarget` | 0,2 | Le fichier s'ouvre dans l'application |
| D5 | Réserver la bande d'écran (option) | P | `SHAppBarMessage` | 0* | Une fenêtre maximisée ne passe pas dessous |
| D6 | Reprise après redémarrage de l'Explorateur | P | `TaskbarCreated` | 0* | Dock revenu en moins de 3 s |
| D7 | Grossissement au survol | P | Cosinus, fenêtre agrandie au survol | 1,5 T | Fluide à 120 Hz, désactivable |
| D8 | Rebond au lancement | P | Animation bornée | 0* | S'arrête à l'apparition de la fenêtre ou après 5 s |
| D9 | Masquage automatique | P | Bande sensible de 2 px | 0* | Pas de scintillement au bord |
| D10 | Masquage « intelligent » | M | Géométrie de la fenêtre active | 0* | Se cache seulement si une fenêtre le touche |
| D11 | Position bas, gauche, droite | P | Mise en page unique orientable | 0* | Les trois positions fonctionnent |
| D12 | Taille, espacement, 4 verres | P | Verre simulé calculé une fois | 1 | Changement visible aussitôt |
| D13 | Genie, aspiration, échelle, aucune | P | Bandes de miniatures DWM (repli : échelle) | 1 T | Environ 300 ms, fenêtre détruite ensuite |
| D14 | Aperçus au survol | P | `DwmRegisterThumbnail` | 0,5 T | Miniature libérée dès la fin du survol |
| D15 | Clics gauche, milieu, droit | P | Gestion des fenêtres | 0* | Chaque action conforme au prompt |
| D16 | Jump list | P | `IApplicationDocumentLists`, tâches si lisibles | 0,3 T | Éléments récents affichés, limite notée |
| D17 | Écrans et DPI multiples | P | Per-Monitor V2 | 1 par écran | Net sur chaque écran |
| D18 | Bureau, verrouillage, thème, accent | P | Messages système | 0* | Suivi sans redémarrer |
| D19 | Masquer la barre Windows | P | `ABM_SETSTATE` | 0 | État d'origine rétabli dans tous les cas |
| D20 | Corbeille et Téléchargements | M | Éléments du Shell | 0,2 | Dépôt et ouverture |
| D21 | Groupes d'applications | M, N | Icône dépliable | 0,3 T | Création par glisser-déposer |

## 2. Barre supérieure

| N° | Fonction | Source | Technique | Mo | Critère d'acceptation |
|---|---|---|---|---|---|
| B1 | Barre réservée ou flottante, par écran | P | AppBar | 0,5 | Hauteur réglable, zone de travail juste |
| B2 | Quatre dispositions | F | Mise en page paramétrée, dessin original | 0* | Bascule immédiate |
| B3 | Menu de l'application active | P | Nom et actions de fenêtre ; menus Win32 classiques si présents | 0,2 | Aucune option fausse affichée |
| B4 | Horloge et date | P | Minuterie alignée sur la minute | 0* | Jamais plus d'une seconde de retard |
| B5 | Réseau, volume, batterie | P | Notifications système | 0,5 | Batterie absente si le PC n'en a pas |
| B6 | Témoins micro et caméra | P | `RegNotifyChangeKeyValue` | 0* | Apparition en moins de 1 s, lecture seule |
| B7 | Disposition du clavier | P | Événement de focus | 0* | Juste après un changement de fenêtre |
| B8 | Icônes de notification | P | UI Automation, à la demande | 2 T | Partiel et annoncé comme tel |
| B9 | Centre de contrôle | P | Audio Windows, DDC/CI, `ms-settings:` | 0,5 T | Luminosité masquée si non prise en charge |
| B10 | Volume par application | N, Z | Sessions audio | 0,2 T | Réglage effectif par application |

## 3. Île musicale

| N° | Fonction | Source | Technique | Mo | Critère d'acceptation |
|---|---|---|---|---|---|
| I1 | Déplacer, redimensionner, mémoriser | P | Fenêtre layered | 0,5 | Position par écran et par profil |
| I2 | Titre, pochette, progression, commandes | P | GSMTC par événements | 3 | Changement de titre en moins de 500 ms |
| I3 | Choix de la session | P | `GetSessions` | 0* | Choix conservé tant que la source existe |
| I4 | Quatre reflets | P | Couleurs calculées une fois par pochette | 0* | Aurore arrêtée au repos |
| I5 | Aspect par scène | P, F | Réglage enregistré | 0* | Rétabli au changement de scène |
| I6 | Pastille, étendue, masquée | P | Animation de taille | 0,8 T | Surface réduite après repli |

## 4. Visualiseur

| N° | Fonction | Source | Technique | Mo | Critère d'acceptation |
|---|---|---|---|---|---|
| V1 | Derrière les icônes | P | Enfant de `Progman` (24H2) ou `WorkerW` | 0* | Icônes visibles et cliquables |
| V2 | 12 scènes originales | P | Dessin CPU 640×360, agrandi à l'affichage | 2 | 30 i/s, moins de 4 % de CPU au total |
| V3 | Forme, 8 palettes + 2, sensibilité, lissage, symétrie | P | Paramètres communs | 0* | Effet visible de chaque réglage |
| V4 | Vue immersive | P | Même rendu, fenêtre plein écran | 0* | Échap rend le bureau intact |
| V5 | Pause sur un temps fort, image PNG | P | Flux spectral des basses, WIC | 1 T | Figée au battement suivant |
| V6 | Égaliseur d'analyse | P | Gain par bande | 0* | N'altère jamais le son entendu |
| V7 | Capture de sortie | P | WASAPI en boucle, par événements | 1 | Aucun réveil quand rien n'est joué |
| V8 | Changement de périphérique | P | `IMMNotificationClient` | 0* | Reprise en moins de 2 s |
| V9 | Pause automatique | P, L, W | Mode calme (C6) | 0 | 0 image par seconde si le bureau est couvert |

## 5. Widgets

| N° | Fonction | Source | Technique | Mo | Critère d'acceptation |
|---|---|---|---|---|---|
| W0 | Tailles S, M, L, aimantation, verrou, aperçu | P, R | Moteur déclaratif commun | 1 | Position conservée, aucun chevauchement |
| W1 | Horloge à cadran personnalisable | P, F | Vecteur | 0,3 | Une image par seconde au plus |
| W2 | Horloges mondiales (6) | P | Fuseaux Windows | 0,3 | Heure d'été juste |
| W3 | Comptes à rebours | P | Minuterie + toast | 0,3 | Alerte à l'échéance |
| W4 | Météo | P | Open-Meteo, WinHTTP | 1 T | 15 min minimum entre appels, source affichée |
| W5 | Calendrier et `.ics` local | P | Analyseur borné | 0,4 | Fichier malformé refusé proprement |
| W6 | Rappels | P | Fichier local + toast | 0,3 | Répétition juste après redémarrage |
| W7 | Focus | P | Minuterie | 0,3 | Continue si le widget est masqué |
| W8 | Système | P | API Windows, toutes les 2 s | 0,3 | Aucun relevé si non visible |
| W9 | Batteries | P | Énergie + périphériques exposés | 0,4 | Message clair si rien n'est disponible |
| W10 | Lecture en cours | P | Données de l'île | 0,3 | Synchronisé avec l'île |
| W11 | Photos | P | WIC à la taille d'affichage | 1 | Jamais d'image entière en mémoire |
| W13 | Boule à neige et saisons | P, F | Particules plafonnées | 0,5 | Arrêt hors écran |
| W14 | Neige sur le dock (option) | P, F | Relief de hauteur | 0,2 | S'efface au passage de la souris |
| W15 | Pile de widgets | F | Plusieurs widgets, un seul affiché | 0* | Défilement à la molette |
| W16 | Texte adapté au fond d'écran | F | Luminance sous le widget | 0* | Contraste 4,5:1 au minimum |

## 6. Profils, recherche, grille

| N° | Fonction | Source | Technique | Mo | Critère d'acceptation |
|---|---|---|---|---|---|
| T1 | Profils complets, copie, export, import | P | TOML versionné | 0,2 | Un export réimporté est identique |
| T2 | Bascule manuelle, horaire, par application | P, S | Événement de focus | 0* | Moins d'une seconde |
| T3 | 4 profils originaux | P | Fichiers de données | 0 | Noms et images originaux |
| T4 | Thèmes rechargés à chaud, codes de partage | P | Surveillance de dossier | 0,1 | Code invalide refusé sans effet |
| T5 | Une couleur pour tout le bureau | P | Couleurs dérivées, contraste contrôlé | 0* | Tous les modules suivent |
| T6 | Accent tiré du fond d'écran | S | Calcul unique | 0* | Recalculé au changement de fond |
| T7 | Fond d'écran du profil : fixe, dossier en rotation, visualiseur | P | `IDesktopWallpaper` | 0,2 T | Fond d'origine mémorisé et rétablissable |
| T8 | Teinte du fond d'écran selon l'accent | P | Copie teintée dans le dossier de l'application | 9 T | Image d'origine jamais modifiée |
| G1 | Recherche globale : applications, fichiers récents | P | `RegisterHotKey`, index compact | 2 T | Premier résultat en moins de 50 ms |
| G2 | Calculs et unités | P | Interpréteur maison | 0* | Entrée hostile sans plantage |
| G3 | Grille d'applications, dossiers | P | Icônes visibles seulement | 3 T | Mémoire rendue à la fermeture |

## 7. Studio et bibliothèque

| N° | Fonction | Source | Technique | Mo | Critère d'acceptation |
|---|---|---|---|---|---|
| S1 | Format `.widget` déclaratif | P | JSON à schéma, interpréteur borné | 0,5 | Aucun contenu exécutable accepté |
| S2 | Permissions | P | Refus par défaut | 0 | Accès non déclaré refusé et affiché |
| S3 | Éditeur avec aperçu | P | Processus séparé | ≤ 50 à part | 0 Mo une fois fermé |
| S4 | Galerie locale et import | P | Validation stricte | à part | Archives piégées refusées |
| S5 | Index distant signé (option) | P | SHA-256 + Ed25519 | T | Signature fausse refusée |
| S6 | Visite guidée | F | Écrans locaux | à part | Peut être passée et relancée |

## 8. Confort et fiabilité

| N° | Fonction | Source | Technique | Mo | Critère d'acceptation |
|---|---|---|---|---|---|
| C1 | Masquer et ranger les icônes du bureau | P | Liste du bureau, état mémorisé | 0 | Rétabli par le Guardian |
| C2 | Secouer pour retrouver le curseur | P | Hook souris minimal | 0,3 T | Aucune donnée conservée |
| C3 | Ondulation au clic | P | Fenêtre temporaire | 0,1 T | Ne bloque jamais le clic |
| C4 | Touche Windows | P | Hook clavier dans un seul fichier | 0* | Autres raccourcis Windows intacts |
| C5 | Fond animé d'une autre application | P | `Windows.Graphics.Capture`, désactivé | 10+ T | Avertissement mémoire avant activation |
| C6 | Mode calme | P | Trois signaux système | 0 | Hooks et capture audio retirés |
| C7 | Règles par application | W, S | Nom de l'exécutable | 0* | Jeu exclu : aucune surface affichée |
| C8 | Démarrage avec Windows, toasts | P | `HKCU\...\Run` | 0,2 | Clé retirée à la désinstallation |
| C9 | Guardian | P | Attente sur le processus | 1 | Restauration après un arrêt brutal |
| C10 | Détection de blocage | F | Signal de vie | 0* | Relance en environ 20 s |
| C11 | `--restore-system`, Ctrl+Alt+Q | P | Fichier marqueur | 0 | Fonctionne sans l'application lancée |
| C12 | Mises à jour signées | P | WinHTTP + Ed25519 | T | Jamais sans accord |
| C13 | Migrations et journal local | P | Versions, rotation 2 Mo | 0,1 | Ancien réglage converti sans perte |
| C14 | Réduire les animations, contraste élevé | P, F | Réglages Windows suivis | 0 | Appliqué sans redémarrer |
| C15 | Trois langues | P | Textes compilés | 0,1 | Aucun texte manquant |
| C16 | Clavier et noms accessibles | P | Contrôles natifs, UI Automation | 0,5 | Réglages utilisables sans souris |
| C17 | Ne pas déranger | P | État lu ; lien vers les réglages Windows | 0 | Aucun toast pendant ce mode |
| C18 | Archive portable et installateur par utilisateur | P | Inno Setup, sans administrateur | 0 | Désinstallation sans trace, données au choix |
| C19 | Mesures et garde-fou mémoire | P | `measure.ps1`, option `mem-guard` | 0 | Chiffres réels, ou « non mesuré » |
| C20 | Démarrage rapide | P | Modules chargés à la demande | 0 | Dock affiché en 1 s au plus |
| C21 | Windows 10 dégradé | P | Détection des capacités | 0 | Verre simulé, aucun plantage ; non testable ici |

Note C11 : Ctrl+Alt+Q gêne la saisie de `@` sur certains claviers (AltGr+Q). Familiar a retiré ce raccourci pour cette raison. Sur un clavier français, `@` est sur AltGr+0, donc il est conservé, mais modifiable.

## Fonctions écartées

| Fonction | Source | Raison |
|---|---|---|
| Bourse | P, F | Retirée à la demande de l'auteur (22/12/2026) |
| Paroles des chansons | F, Z, N | Service réseau hors de la liste fermée |
| Assistant IA, suivi d'usage IA | M, N | Compte et réseau interdits |
| Historique du presse-papiers | Z | Conserve des données privées |
| Partage de fichiers local | Z | Ouvre un accès réseau |
| Remplacement d'Alt+Tab, tuiles | Z, S | Hors sujet, hooks supplémentaires |
| Fond d'écran vidéo ou web | L, N | Décodeur ou navigateur trop lourd |
| Scripts Lua | R | Code arbitraire interdit |
| Curseurs personnalisés | F | Modifie le système pour un gain faible |
| Compte, licence, bibliothèque en ligne | F | Contraire à la règle 3 |
| Docks à onglets | O | Couvert par les groupes (D21) |

Ajouts demandés le 22 décembre 2026 : widget de nettoyage du PC, recherche en écrivant sur le bureau vide, choix de la ville par une liste.
