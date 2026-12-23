//! Logique pure du produit : aucune dépendance à Windows, aucun `unsafe`.
#![forbid(unsafe_code)]

pub mod art;
pub mod bridge;
pub mod cache;
pub mod calc;
pub mod catalog;
pub mod clean;
pub mod command;
pub mod date;
pub mod dock;
pub mod files;
pub mod footage;
pub mod glyphs;
pub mod google;
pub mod grid;
pub mod ics;
pub mod paint;
pub mod pinned;
pub mod restart;
pub mod restore;
pub mod scenes;
pub mod search;
pub mod settings;
pub mod spectrum;
pub mod theme;
pub mod update;
pub mod vector;
pub mod video;
pub mod weather;
pub mod widgets;

pub const NAME: &str = "Lucarne";
/// Nom du dossier de données dans le profil Windows.
pub const DATA_DIR: &str = NAME;
