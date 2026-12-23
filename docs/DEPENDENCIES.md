# Dépendances

Versions exactes dans `Cargo.lock`, compilation avec `--locked`. Licences lues dans les paquets le 22/12/2026. Le coût mémoire de chaque bibliothèque n'est pas mesuré séparément.

## Choisies

| Paquet | Version | Licence | Raison | Livré avec le produit |
|---|---|---|---|---|
| `windows` | 0.101.0 | MIT ou Apache-2.0 | Appels officiels à Windows | oui |
| `windows-core` | 0.101.0 | MIT ou Apache-2.0 | Réception des changements de volume | oui |
| `serde` | 1.0.230 | MIT ou Apache-2.0 | Lecture stricte des fichiers | oui |
| `serde_json` | 1.0.157 | MIT ou Apache-2.0 | Marqueur de restauration, messages | oui |
| `ar_archive_writer` | 0.5.5 | Apache-2.0 avec exception LLVM | Outil de fabrication `tools/dlltool` | non |

## Entraînées par les précédentes
MIT ou Apache-2.0 : `itoa` 1.0.19, `proc-macro2` 1.0.107, `quote` 1.0.47, `serde_core` et `serde_derive` 1.0.230, `syn` 2.0.119 et 3.0.10, `object` 0.39.1, et `windows-*` 0.101.0 (`collections`, `core`, `future`, `implement`, `interface`, `link`, `numerics`, `reference`, `result`, `strings`, `threading`, `time`).
Autres : `memchr` 2.8.4 (Unlicense ou MIT), `zmij` 1.0.23 (MIT), `unicode-ident` 1.0.27 (MIT ou Apache-2.0, et Unicode-3.0).

`cargo audit`, `cargo deny` et la liste SBOM ne sont pas encore faits.
