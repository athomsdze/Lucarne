//! Pictogrammes de la maquette, dessinés dans un carré de 20 sur 20.

use crate::paint::Canvas;
use crate::vector::{Shape, svg};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Glyph {
    Files,
    Search,
    Network,
    Offline,
    Volume,
    Muted,
    Sun,
    Moon,
    Bluetooth,
    Previous,
    Next,
    Pause,
    Play,
    Music,
    Settings,
    Clock,
    Calendar,
    Wave,
    Photos,
    Close,
    Plus,
    Minus,
    Check,
    Shield,
    Mouse,
    Layers,
    Island,
    Camera,
    Micro,
    CloudSun,
    Cloud,
    Rain,
    Snow,
    Fog,
    Storm,
    Broom,
    Pin,
    Power,
    Mail,
    Drive,
    Star,
    Trash,
    Folder,
    Upload,
    Reload,
}

impl Glyph {
    fn path(self) -> &'static str {
        match self {
            Self::Files => {
                "M3 6.5V15a1.5 1.5 0 0 0 1.5 1.5h11A1.5 1.5 0 0 0 17 15V7.5A1.5 1.5 0 0 0 15.5 6H10L8.3 4H4.5A1.5 1.5 0 0 0 3 5.5z"
            }
            Self::Search => "M9 3.5a5.5 5.5 0 1 0 0 11a5.5 5.5 0 0 0 0-11zM13 13l4 4",
            Self::Network => {
                "M2.5 8.5a11 11 0 0 1 15 0M5 11.3a7.3 7.3 0 0 1 10 0M7.7 14a3.4 3.4 0 0 1 4.6 0M10 16.5h.01"
            }
            Self::Offline => {
                "M5 11.3a7.3 7.3 0 0 1 10 0M7.7 14a3.4 3.4 0 0 1 4.6 0M10 16.5h.01M4 3.5l12 13"
            }
            Self::Volume => "M3 8v4h3l4 3.5v-11L6 8zM13 7.5a4 4 0 0 1 0 5M15 5.5a7 7 0 0 1 0 9",
            Self::Muted => "M3 8v4h3l4 3.5v-11L6 8zM13 8l4 4M17 8l-4 4",
            Self::Sun => {
                "M10 6.5a3.5 3.5 0 1 0 0 7a3.5 3.5 0 0 0 0-7zM10 2.5v1.5M10 16v1.5M2.5 10H4M16 10h1.5M4.7 4.7l1 1M14.3 14.3l1 1M15.3 4.7l-1 1M5.7 14.3l-1 1"
            }
            Self::Moon => "M16 12A6.8 6.8 0 0 1 8 4a6.8 6.8 0 1 0 8 8z",
            Self::Bluetooth => "M6 6.5l8 7l-4 3.5v-14l4 3.5l-8 7",
            Self::Previous => "M15 5v10l-7-5zM5.5 5v10",
            Self::Next => "M5 5v10l7-5zM14.5 5v10",
            Self::Pause => "M7 5v10M13 5v10",
            Self::Play => "M6.5 4.5v11l9-5.5z",
            Self::Music => {
                "M7.5 15V5l8-1.5v10M7.5 15a2 2 0 1 1-4 0a2 2 0 0 1 4 0zM15.5 13.5a2 2 0 1 1-4 0a2 2 0 0 1 4 0z"
            }
            Self::Settings => {
                "M4 6h7M15 6h1M4 14h1M9 14h7M13 4.2a1.8 1.8 0 1 0 0 3.6a1.8 1.8 0 0 0 0-3.6zM7 12.2a1.8 1.8 0 1 0 0 3.6a1.8 1.8 0 0 0 0-3.6z"
            }
            Self::Clock => "M10 3a7 7 0 1 0 0 14a7 7 0 0 0 0-14zM10 6v4l2.8 1.8",
            Self::Calendar => "M3.5 5h13v11.5h-13zM3.5 8.5h13M7 3.5V6M13 3.5V6",
            Self::Wave => "M3 10h.01M5.8 7.5v5M8.6 4.5v11M11.4 7v6M14.2 5.5v9M17 9v2",
            Self::Photos => "M3 4.5h14v11H3zM3 13l4-3.5l3 2.5l3-3.5l4 4M7.5 7.5h.01",
            Self::Power => "M6.2 5.8a6 6 0 1 0 7.6 0M10 3v6.5",
            Self::Mail => "M3 5h14v10.5H3zM3 5.5l7 5.5l7-5.5",
            Self::Drive => {
                "M7.5 3.5h5l5 8.5l-2.5 4.5H5L2.5 12zM7.5 3.5l5 8.5h5M12.5 12H7.5l-2.5 4.5"
            }
            Self::Star => {
                "M10 3l2.1 4.5l4.9 0.6l-3.6 3.4l0.9 4.9l-4.3 -2.4l-4.3 2.4l0.9 -4.9l-3.6 -3.4l4.9 -0.6z"
            }
            Self::Folder => "M3 15.5V5h5l1.8 2H17v8.5z",
            Self::Upload => "M10 13V4M6.5 7.5L10 4l3.5 3.5M4 13v3h12v-3",
            Self::Trash => {
                "M4 5.5h12M8 5.5V3.5h4V5.5M5.5 5.5l0.8 11h7.4l0.8 -11M8.5 8.5V13.5M11.5 8.5V13.5"
            }
            Self::Reload => "M15.5 10a5.5 5.5 0 1 1-1.7-4M15.5 3.5v3h-3",
            Self::Close => "M5 5l10 10M15 5L5 15",
            Self::Plus => "M10 4v12M4 10h12",
            Self::Minus => "M4 10h12",
            Self::Check => "M4.5 10.5l3.7 3.7L15.5 6.5",
            Self::Shield => "M10 3l6 2.2v4.3c0 3.6-2.5 6.2-6 7.5c-3.5-1.3-6-3.9-6-7.5V5.2z",
            Self::Mouse => "M10 3a4 4 0 0 1 4 4v6a4 4 0 0 1-8 0V7a4 4 0 0 1 4-4zM10 6v2.5",
            Self::Layers => {
                "M10 3.5l7 3.5l-7 3.5l-7-3.5zM3.5 10.3l6.5 3.2l6.5-3.2M3.5 13.3l6.5 3.2l6.5-3.2"
            }
            Self::Island => {
                "M3 4.5h14v11H3zM7 4.5v1.2a1.5 1.5 0 0 0 1.5 1.5h3A1.5 1.5 0 0 0 13 5.7V4.5"
            }
            Self::CloudSun => {
                "M5 16.5h7.4a2.8 2.8 0 0 0 0.4 -5.6a4.1 4.1 0 0 0 -7.9 -0.5A3.05 3.05 0 0 0 5 16.5zM10.9 5.2a2.8 2.8 0 1 1 4.7 3.1M13.2 1.4v0.9M17.2 3l-0.6 0.6M18.8 7h-0.9M9.2 3l0.6 0.6"
            }
            Self::Cloud => {
                "M6 15.5h8.2a3.1 3.1 0 0 0 0.4 -6.2a4.6 4.6 0 0 0 -8.9 -0.6A3.4 3.4 0 0 0 6 15.5z"
            }
            Self::Rain => {
                "M6 12.5h8.2a3.1 3.1 0 0 0 0.4 -6.2a4.6 4.6 0 0 0 -8.9 -0.6A3.4 3.4 0 0 0 6 12.5zM7.2 15.2l-0.9 2.2M10.6 15.2l-0.9 2.2M14 15.2l-0.9 2.2"
            }
            Self::Snow => {
                "M6 12.5h8.2a3.1 3.1 0 0 0 0.4 -6.2a4.6 4.6 0 0 0 -8.9 -0.6A3.4 3.4 0 0 0 6 12.5zM7 15.6h0.01M10 17.4h0.01M13 15.6h0.01"
            }
            Self::Fog => {
                "M6 12.5h8.2a3.1 3.1 0 0 0 0.4 -6.2a4.6 4.6 0 0 0 -8.9 -0.6A3.4 3.4 0 0 0 6 12.5zM5 15.2h10M7 17.7h6"
            }
            Self::Storm => {
                "M6 12.5h8.2a3.1 3.1 0 0 0 0.4 -6.2a4.6 4.6 0 0 0 -8.9 -0.6A3.4 3.4 0 0 0 6 12.5zM10.8 13.2l-2 2.6h2.8l-2 2.6"
            }
            Self::Broom => {
                "M12.5 3L9.6 9.4M6.2 8.6l6.6 3M5.6 9.8c-0.6 2.6-1.4 4.4-3 6.2l9 1c1-1.8 1.5-3.4 1.6-5M6.6 16.3l1-2.4M9.4 16.7l0.7-2.2"
            }
            Self::Pin => {
                "M10 17.2c3.2-3.6 4.9-6.3 4.9-8.7a4.9 4.9 0 0 0-9.8 0c0 2.4 1.7 5.1 4.9 8.7zM10 6.7a1.8 1.8 0 1 0 0 3.6a1.8 1.8 0 0 0 0-3.6z"
            }
            Self::Camera => "M3 6h10v8H3zM13 9l4-2.2v6.4L13 11",
            Self::Micro => {
                "M10 3a2.5 2.5 0 0 1 2.5 2.5v4a2.5 2.5 0 0 1-5 0v-4A2.5 2.5 0 0 1 10 3zM5 9.5a5 5 0 0 0 10 0M10 14.5V17"
            }
        }
    }

    fn solid(self) -> bool {
        matches!(self, Self::Previous | Self::Next | Self::Play)
    }

    /// Coin haut gauche `(x, y)`, côté `size`.
    pub fn draw(self, c: &mut Canvas, x: f32, y: f32, size: f32, ink: u32) {
        let k = size / 20.0;
        // Le trait reste fin quand le pictogramme grandit.
        let line = if size > 24.0 { 1.05 } else { 1.35 };
        let mut s = Shape::new();
        for l in svg(self.path()) {
            let l: Vec<_> = l.iter().map(|p| (x + p.0 * k, y + p.1 * k)).collect();
            s.trace(&l, if self == Self::Pause { 2.4 } else { line } * k);
            if self.solid() {
                s = s.polygon(l);
            }
        }
        c.ink(&s, ink);
    }
}
