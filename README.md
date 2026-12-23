# Lucarne

Un bureau plus agréable pour Windows 11 : dock, barre du haut, île musicale, widgets, recherche et visualiseur. Gratuit, sans compte ni publicité.

## Installer

Télécharge `Lucarne-Setup.exe` depuis la [dernière version](../../releases/latest), puis ouvre-le. L'installateur n'est pas signé par un éditeur reconnu : Windows peut afficher un avertissement.

Lucarne se met ensuite à jour tout seul depuis cette page. Chaque version est contrôlée par une signature avant d'être lancée. Ça se coupe dans Réglages, Système.

**Ctrl+Alt+Q** ferme Lucarne et remet Windows comme avant, à tout moment.

## Fabriquer

Il faut Rust et PowerShell 7.

```powershell
.\tools\cargo.ps1 test --locked --workspace
.\tools\setup.ps1
```

L'installateur arrive dans `dist`.

## Publier une version

Augmenter `version` dans `Cargo.toml`, enregistrer et envoyer le projet, puis :

```powershell
.\tools\publier.ps1 -Notes "Ce qui change"
```

La clé de signature reste sur le PC de l'auteur, hors du projet.

## Documents

[Avancement](docs/PROGRESS.md) · [Limites](docs/LIMITATIONS.md) · [Connecter Google](docs/GOOGLE.md) · [Accès à Internet](docs/NETWORK.md) · [Sécurité](docs/SECURITY.md) · [Architecture](docs/ARCHITECTURE.md)
