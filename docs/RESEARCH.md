# Recherche (phase 0) — 22 décembre 2026

Légende :
- **[V]** vérifié : lu sur la page citée.
- **[PC]** vérifié en lecture seule sur le PC de test.
- **[R]** rapporté par un résumé de recherche, page non ouverte : à prendre avec prudence.
- **[S]** supposé : à prouver par un essai.

Les chiffres donnés par les éditeurs sont leurs déclarations, pas des mesures de ma part.

## 1. PC cible [PC]

| Élément | Valeur |
|---|---|
| Système | Windows 11 Pro, build 26300 |
| Écran | 1 seul, 1920×1080, 120 Hz, échelle 100 % |
| Machine | PC fixe, sans batterie |
| Thème | Sombre, transparence active, accent `#4A51A8` |
| Barre des tâches | En bas, 40 px, icônes alignées à gauche |
| Bureau | `Progman` porte `WS_EX_NOREDIRECTIONBITMAP`, `SHELLDLL_DefView` est son enfant « layered » : structure 24H2. Aucun `WorkerW` enfant pour l'instant |
| Musique en cours (GSMTC) | `RequestAsync` réussit depuis un processus non empaqueté (0 session au moment du test) |
| WebP | Décodé par WIC, grâce à l'extension WebP du Store (1.2.47.0) |
| Outils | Rust, Git, compilateur C et Inno Setup : non trouvés |

Conséquences : plusieurs écrans, DPI mixtes et batterie ne pourront pas être testés tels quels.

## 2. Fonctions

### Familiar Desktop 2.0.9 [V]
Sources : [accueil](https://familiardesktop.com/), [notes de version](https://familiardesktop.com/familiar-2.html), [confidentialité](https://familiardesktop.com/privacy.html), [conditions bêta](https://familiardesktop.com/terms.html), [compte](https://familiardesktop.com/account/).

- **Visualiseur** : 11 scènes, palettes, pause sur un temps fort avec image enregistrable, usage en fond d'écran.
- **Widgets** : 13 (boule à neige, focus, bourse, système, lecture en cours, horloges mondiales, compte à rebours, météo, horloge, batteries, calendrier, photos, rappels). Redimensionnement par un coin, empilement, texte adapté au fond d'écran, aperçu avant ajout.
- **Île** : déplacement et taille au clavier + souris, 4 reflets, luminosité, aspect enregistré par scène.
- **Barre** : 4 dispositions, 3 matières, icônes de notification, témoins de confidentialité.
- **Autres** : 4 profils, éditeur de cadran, Studio, bibliothèque, égaliseur, neige sur le dock, curseur à retrouver, ondulation au clic, visite guidée, panneau d'accessibilité.
- **Fiabilité** : récupération d'un blocage en environ 20 s, avec restauration de la barre des tâches.
- **Mémoire annoncée** : 56 Mo au total (53,4 + 1,9 + 0,5), capture du Gestionnaire des tâches du 27 novembre 2026. **Notre plafond de 50 Mo est donc plus strict que le produit de référence.**

### Dépôts autorisés [V, pages GitHub ; code source non lu]

| Projet | Licence affichée | À retenir |
|---|---|---|
| [Muelle](https://github.com/crafter-station/Muelle) | MIT | Dock, barre, aperçus, groupes en éventail, masquage « intelligent ». Genie par **DLL injectée** : interdit chez nous. L'[issue 306](https://github.com/crafter-station/Muelle/issues) signale un plantage de VALORANT lié à ce hook |
| [Azr](https://github.com/Ericismee/Azr) | PolyForm Noncommercial | Dock, île, widgets, recherche. Annonce 6,6 Mo + 0,6 Mo pour le compagnon, en une seule observation. Plusieurs plaintes de texte flou ou cassé |
| [familiar-desktop](https://github.com/cristian3308/familiar-desktop) | Aucune | 241 Mo avec OpenGL, puis environ 21 Mo en dessin CPU, mais **mesuré sous Wine**, pas sous Windows. Restauration par fichier marqueur. Genie par 64 bandes de miniatures DWM |

Muelle : environ 3 Mo au repos selon son développeur [R, [daily.dev](https://daily.dev/posts/replacing-the-windows-taskbar-with-a-3-mb-macos-style-rust-dock-and-an-ai-usage-menu-bar-vwjqf37px)].

### Logiciels comparables

| Logiciel | Fonctions utiles à retenir | Plaintes ou limites |
|---|---|---|
| [Seelen UI](https://github.com/eythaann/Seelen-UI) [V] | Accent tiré du fond d'écran, règles par application, widgets | [Issues](https://github.com/eythaann/Seelen-UI/issues) : dock derrière les fenêtres, menu sur le mauvais écran, raccourcis bloquant le clavier. [Fuite mémoire liée à WebView2](https://seelen.io/blog/seelen-faq) [R] |
| [Lively](https://github.com/rocksdanister/lively) [V] | Pause en plein écran, sur batterie, en bureau à distance | Écritures disque de WebView2, écrans mélangés, plainte sur une télémétrie sans avis |
| [Wallpaper Engine](https://help.wallpaperengine.io/en/performance/game.html) [V] | Pause en jeu, option « arrêter et libérer la mémoire », [règles par application](https://help.wallpaperengine.io/en/functionality/applicationrules.html) | Aucun chiffre de mémoire publié sur ces pages |
| [Rainmeter](https://docs.rainmeter.net/manual/) [V] | Position, transparence et aimantation par widget | Scripts Lua : écarté chez nous |
| [ObjectDock](https://www.stardock.com/products/objectdock/) [V] | Docks à onglets, mode « fantôme » | Aucun chiffre de mémoire |
| [Start11](https://www.stardock.com/products/start11/) [V] | Groupes d'applications, widgets dans le menu | Aucun chiffre de mémoire |
| [Poni](https://github.com/liimalim/Poni) [V] | Volume par application, widgets tirés du dock | Dépend de WebView2 |
| [Notchify](https://notchify.app/en/) [V] | 8 positions pour l'île | Boutique uniquement |
| [Dockable](https://store.steampowered.com/app/4915150/) [R] | Taille et grossissement réglables, thème automatique | Aucun avis trouvé |
| MacDock | Rien de fiable trouvé | — |

**Leçons** : les ennuis récurrents sont l'ordre des fenêtres, le multi-écran, le texte flou, la mémoire de WebView2 et les conflits avec les jeux. Ce sont nos cas de test prioritaires.

## 3. Graphisme et animations

- **Durées et courbes Windows** [V, [mouvement](https://learn.microsoft.com/en-us/windows/apps/design/signature-experiences/motion)] : 83, 167, 250, 333 ms ; entrée `cubic-bezier(0,0,0,1)` ; déplacement `(0.55,0.55,0,1)` ; sortie douce `(1,0,1,1)`.
- **Rayons** [V, [géométrie](https://learn.microsoft.com/en-us/windows/apps/design/signature-experiences/geometry)] : 8 px pour les fenêtres, 4 px pour les contrôles.
- **Texte** [V, [typographie](https://learn.microsoft.com/en-us/windows/apps/design/signature-experiences/typography)] : Segoe UI Variable ; 12/16, 14/20, 18/24, 20/28, 28/36, 40/52, 68/92 ; minimum 12 px normal.
- **Contraste** [V] : [4,5:1 pour le texte](https://learn.microsoft.com/en-us/windows/apps/design/accessibility/accessible-text-requirements), [3:1 pour les contrôles](https://www.w3.org/WAI/WCAG22/Understanding/non-text-contrast.html).
- **Genie** [V, [article de H. Shah](https://blog-44o.pages.dev/blog/recreating-the-mac-genie-effect)] : deux phases qui se chevauchent (les bords se resserrent, puis l'image glisse), côtés adoucis, 0,7 s choisi à l'œil. Notre cible est 300 ms.
- Flou, teintes et bruit : aucune valeur publiée par Microsoft ni par Familiar sur les pages lues. Nos valeurs sont donc les nôtres.
- Images regardées le 22/12/2026 ([Familiar](https://familiardesktop.com/), [Muelle](https://muelle.crafter.run/), [Azr](https://github.com/Ericismee/Azr), [Notchify](https://notchify.app/en/)). Points communs : vraies icônes en couleur, verre sombre à liseré fin, dock centré avec corbeille, fond spectaculaire, île noire. Muelle et Notchify placent aussi heure, météo ou musique dans le dock. Rien n'est copié. MyDockFinder et les autres n'ont pas été regardés en images.

## 4. Technique Windows

| Sujet | Fait | Conséquence |
|---|---|---|
| [AppBar](https://learn.microsoft.com/en-us/windows/win32/shell/application-desktop-toolbars) [V] | Suite QUERYPOS, SETPOS, déplacement ; un seul appbar masqué par bord ; `ABM_REMOVE` obligatoire | La barre Windows masquée occupe déjà le bas : le dock ne s'y enregistre pas en masquage automatique |
| [ABM_SETSTATE](https://learn.microsoft.com/en-us/windows/win32/shell/abm-setstate) [V] | Fixe l'état complet, renvoie toujours vrai | Relire l'état après écriture ; mémoriser l'original avant |
| [SetWinEventHook](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwineventhook) [V] | Hors contexte : événements livrés au thread appelant, qui doit traiter les messages | Aucun thread ni DLL en plus |
| [Miniatures DWM](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/nf-dwmapi-dwmregisterthumbnail) [V] | Deux fenêtres de premier niveau ; [recadrage et opacité](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ns-dwmapi-dwm_thumbnail_properties) possibles | Aperçus et Genie sans copier l'image chez nous |
| [Fenêtres layered](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-updatelayeredwindow) [V] | `UpdateLayeredWindow` met à jour toute la fenêtre | Fenêtres petites |
| Flou système [V, [attributs DWM](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwmwindowattribute)] | `SYSTEMBACKDROP_TYPE` depuis 22621 ; effet avec une fenêtre layered non documenté | Verre simulé par défaut, essai du flou système en phase 2 |
| Bureau 24H2 [V, [Lively 2074](https://github.com/lively-community/lively/issues/2074), [Intonaco](https://github.com/p4yy/Intonaco/pull/5)] | Fenêtre enfant de `Progman`, layered alpha 255 **avant** `SetParent`, sous `DefView`, au-dessus de `WorkerW` ; détection par le style de `Progman` | Correspond au PC de test |
| Message `0x052C` | Non documenté, et les sources se contredisent sur les paramètres | Envoyer `(0xD, 1)` une fois, seulement si la couche manque |
| [Capture en boucle](https://learn.microsoft.com/en-us/windows/win32/coreaudio/loopback-recording) [V] | Par événements depuis Windows 10 1703 | Repli par flux de rendu inutile |
| Silence audio [R, [GStreamer](https://gitlab.freedesktop.org/gstreamer/gst-plugins-bad/-/merge_requests/1588)] | Aucune donnée quand rien n'est joué | Le thread dort tout seul ; un lecteur en pause peut toutefois envoyer du silence, à détecter |
| [Hooks bas niveau](https://learn.microsoft.com/en-us/windows/win32/winmsg/lowlevelmouseproc) [V] | Délai maximal 1000 ms, puis retrait silencieux par Windows | Traitement minimal ; réinstallation à la sortie du mode calme |
| Touche Windows [R, [MenuMaskKey](https://www.autohotkey.com/docs/v2/lib/A_MenuMaskKey.htm)] | Une touche neutre injectée empêche l'ouverture de Démarrer | Ignorer nos propres touches injectées |
| [RegisterHotKey](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey) [V] | Échoue si le raccourci est déjà pris ; Windows + touche réservé | Prévenir et proposer un autre raccourci |
| Zone de notification [R, [R. Chen, 2025](https://devblogs.microsoft.com/oldnewthing/20250929-00/?p=111637)] | Aucune API officielle ; UI Automation ne voit que les icônes affichées | Fonction partielle, clairement signalée |
| Icônes du bureau [R] | Commande `0x7402` (bascule) non documentée ; masquage de la liste possible | Masquer la liste, état mémorisé pour le Guardian |
| [Mémoire privée](https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-process_memory_counters_ex2) [V] | `PrivateWorkingSetSize` disponible depuis fin 2023 | Même métrique que le Gestionnaire des tâches |
| [Plein écran](https://learn.microsoft.com/en-us/windows/win32/api/shellapi/ne-shellapi-query_user_notification_state) [V] | 7 états, dont verrouillage et jeu | Un des trois signaux du mode calme |
| Temps fort [R] | Flux spectral positif, seuil adaptatif, traitement par bandes | Appliqué aux basses |

### Mémoire en Rust
- Une image plein écran 1080p en 32 bits pèse **8,3 Mo** (1920 × 1080 × 4). Une surface 640×360 pèse **0,9 Mo**. La taille des surfaces est donc le premier levier.
- `tiny-skia` ajoute environ 200 Ko au programme [R, [dépôt](https://github.com/linebender/tiny-skia)]. Aucune mesure comparable en Mo sous Windows n'a été trouvée : seule la phase 2 tranchera.

### Bibliothèques (crates.io, relevé du jour) [V]

| Crate | Version | Licence | Rust minimal |
|---|---|---|---|
| windows | 0.101.0 | MIT ou Apache-2.0 | 1.85 |
| tiny-skia | 0.12.0 | BSD-3-Clause | non indiqué |
| serde / serde_json | 1.0.230 / 1.0.157 | MIT ou Apache-2.0 | 1.71 |
| toml | 1.2.3 | MIT ou Apache-2.0 | 1.85 |
| ed25519-dalek | 3.0.0 | BSD-3-Clause | 1.85 |
| zip | 9.10.0 | MIT | 1.89 |
| iced | 0.14.0 | MIT | 1.88 |
| slint | 1.19.1 | GPL ou licences Slint | 1.95 |

Slint n'est pas sous licence permissive : écarté par la règle 7.

## 5. Services réseau

- **Open-Meteo** [V, [conditions](https://open-meteo.com/en/terms)] : gratuit pour un usage non commercial, sans clé, moins de 10 000 appels par jour, licence CC-BY 4.0. Il faut **afficher la source**, ainsi que [GeoNames pour les villes](https://open-meteo.com/en/docs/geocoding-api).
- **Bourse** : Stooq est souvent cité comme source sans clé, mais l'adresse testée le 22/12/2026 a répondu **404** [PC] et ses conditions n'ont pas pu être lues. Aucune source sans clé validée. **Fonction abandonnée à la demande de l'auteur.**

## 6. Inaccessible ou non fait

- Chaîne YouTube @FamiliarDesktop : la page renvoie vers un écran de consentement, non contourné. Aucun titre lu, aucune vidéo regardée.
- Bibliothèque de Familiar : contenu chargé dynamiquement, non visible.
- Reddit : aucun fil pertinent trouvé, donc peu d'avis d'utilisateurs hors GitHub.
- Conditions de Stooq : page vide. Liste officielle des codecs WIC : adresse en 404.
- Règles de Wallpaper Engine sur les fenêtres maximisées et la batterie : non trouvées.
- Issues GitHub : surtout les titres, presque jamais le détail.
- Aucun binaire tiers téléchargé, aucun compte créé.
