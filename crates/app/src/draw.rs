//! Dimensions et dessin du dock, selon `docs/DESIGN.md`.

pub use core_portable::art::logo;
use core_portable::catalog::{fallback_tile, stem};
use core_portable::dock::Slot;
use core_portable::paint::{Canvas, Image, Mask, Rect, color};
use core_portable::settings::{Accent, GlassStyle, Look, Mode};
use core_portable::theme::{Rgb, contrast, dominant, hsl, mix, readable_accent};
use core_portable::vector::Shape;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use sys_windows::apps::Com;
use sys_windows::screen::{self, Bounds, Screen};
use sys_windows::{icons, text, wallpaper};

/// Marge autour d'une icône pour son ombre, en part de l'icône.
const ICON_MARGIN: f32 = 0.12;
/// Définition des icônes demandée à Windows : la plus grande qu'il garde.
const SOURCE: usize = 256;

/// Mesures en pixels réels pour l'écran en cours.
#[derive(Debug, Clone, Copy)]
pub struct Sizes {
    pub k: f32,
    pub icon: f32,
    pub gap: f32,
    pub pad: f32,
    /// Hauteur du dock.
    pub bar: f32,
    /// Espace sous le dock.
    pub margin: f32,
    /// Espace au-dessus pour les icônes grossies et l'étiquette.
    pub room: f32,
    pub shadow: f32,
    pub clock: f32,
    pub weather: f32,
    /// Grossissement au survol.
    pub zoom: f32,
}

impl Sizes {
    pub fn new(k: f32, look: &Look) -> Self {
        let r = |v: f32| (v * k).round();
        let icon = look.icon as f32;
        Self {
            k,
            zoom: look.zoom,
            weather: r(66.0),
            icon: r(icon),
            gap: r(8.0),
            pad: r(9.0),
            bar: r(icon + 21.0),
            margin: r(10.0),
            room: r(icon * (look.zoom - 1.0) + 52.0),
            shadow: r(18.0),
            clock: r(80.0),
        }
    }

    pub fn reach(&self) -> f32 {
        2.6 * (self.icon + self.gap)
    }

    pub fn app(&self) -> Slot {
        Slot {
            width: self.icon,
            zooms: true,
        }
    }

    pub fn separator(&self) -> Slot {
        Slot {
            width: self.k.max(1.0).round(),
            zooms: false,
        }
    }

    pub fn fixed(&self, width: f32) -> Slot {
        Slot {
            width,
            zooms: false,
        }
    }

    /// Marge entre le bord du dock et le premier élément.
    pub fn side(&self) -> f32 {
        self.pad + (2.0 * self.k).round()
    }

    /// Bas des icônes, compté depuis le haut du dock.
    pub fn baseline(&self) -> f32 {
        self.pad + self.icon
    }
}

pub struct Theme {
    pub light: bool,
    pub text: Rgb,
    pub accent: Rgb,
    /// Lisible sur l'accent.
    pub on: Rgb,
    pub glass: GlassStyle,
}

impl Theme {
    /// Couleur posée sur un aplat de la couleur du texte.
    pub fn reverse(&self) -> Rgb {
        if self.light {
            [250, 250, 248]
        } else {
            GRAPHITE
        }
    }

    pub fn read(com: &Com, screen: &Screen, look: &Look) -> Self {
        let light = match look.mode {
            Mode::Windows => screen::light_theme(),
            Mode::Sombre => false,
            Mode::Clair => true,
        };
        let raw = match look.accent {
            Accent::Windows => screen::accent(),
            Accent::Fond => dominant(&wall(com, screen).px)[0],
            Accent::Choisi(c) => c,
        };
        let accent = readable_accent(raw, light);
        let dark = [20, 20, 22];
        Self {
            light,
            text: if light { [22, 22, 24] } else { [240, 240, 238] },
            on: if contrast(accent, dark) > contrast(accent, [255; 3]) {
                dark
            } else {
                [255; 3]
            },
            accent,
            glass: look.glass,
        }
    }
}

thread_local! {
    /// Fond d'écran au quart de sa taille, lu une seule fois.
    static WALL: RefCell<Option<(Bounds, Rc<Image>)>> = const { RefCell::new(None) };
}

fn wall(com: &Com, screen: &Screen) -> Rc<Image> {
    WALL.with_borrow_mut(|w| match w {
        Some((area, image)) if *area == screen.full => image.clone(),
        _ => {
            let image = Rc::new(wallpaper::piece(com, screen.full, screen.full, DIV));
            *w = Some((screen.full, image.clone()));
            image
        }
    })
}

/// Le fond d'écran a peut-être changé : il sera relu à la prochaine utilisation.
pub fn forget_wall() {
    WALL.set(None);
}

pub struct Icon {
    /// Prête à l'emploi au repos, sans calcul.
    rest: Image,
    /// Pour les tailles agrandies.
    big: Image,
    /// Taille totale, ombre comprise, rapportée à celle de l'icône.
    ratio: f32,
}

impl Icon {
    /// `plain` : la plus grande version disponible. Chaque taille en est tirée directement.
    fn new(plain: &Image, s: &Sizes) -> Self {
        let made = |side: f32| {
            let side = side.ceil() as usize;
            let margin = (side as f32 * ICON_MARGIN).round() as usize;
            plain
                .shrink(side, side)
                .with_shadow(margin, (side as f32 * 0.03) as usize, 0.3)
        };
        let big = made(s.icon * s.zoom);
        Self {
            rest: made(s.icon),
            ratio: big.w as f32 / (s.icon * s.zoom).ceil(),
            big,
        }
    }

    /// `x` et `bottom` désignent l'icône elle-même, sans son ombre.
    pub fn draw(&self, c: &mut Canvas, x: f32, bottom: f32, size: f32, base: f32, alpha: u32) {
        let total = size * self.ratio;
        let edge = (total - size) / 2.0;
        if (size - base).abs() < 0.01 {
            let side = self.rest.w as f32;
            c.image(
                &self.rest,
                (x - edge).round(),
                (bottom + edge - side).round(),
                side,
                alpha,
            );
        } else {
            c.image(&self.big, x - edge, bottom + edge - total, total, alpha);
        }
    }
}

pub fn load_icon(com: &Com, id: &str, name: &str, s: &Sizes) -> Icon {
    Icon::new(&app_image(com, id, name, SOURCE), s)
}

/// `id` : identité du catalogue, ou chemin d'un programme inconnu de Windows.
pub fn app_image(com: &Com, id: &str, name: &str, side: usize) -> Image {
    let is_path = id.as_bytes().get(1) == Some(&b':');
    let source = if is_path {
        id.to_owned()
    } else {
        format!(r"shell:AppsFolder\{id}")
    };
    // Pour un raccourci dont le programme a disparu, Windows rend une page blanche.
    let known = !is_path || Path::new(id).exists();
    let found = if known {
        shell_icon(com, &source, side)
    } else {
        None
    };
    found.unwrap_or_else(|| tile(name, side))
}

pub fn logo_icon(s: &Sizes) -> Icon {
    Icon::new(&logo(SOURCE), s)
}
pub fn load_trash(com: &Com, s: &Sizes) -> Icon {
    let found = shell_icon(com, "shell:RecycleBinFolder", SOURCE);
    Icon::new(&found.unwrap_or_else(|| tile("Corbeille", SOURCE)), s)
}

/// Taille lue pour une icône qui n'existe pas en grand.
const NATIVE: usize = 48;

fn shell_icon(com: &Com, source: &str, side: usize) -> Option<Image> {
    // Lue plus grande que nécessaire : la réduction donne des bords plus nets.
    let mut image = icons::load(com, source, side.max(SOURCE)).ok()?;
    // Windows entoure d'un cadre les icônes trop petites et les laisse minuscules au milieu.
    let small = |b: [usize; 4]| (b[2] - b[0]).max(b[3] - b[1]) * 2 < image.w;
    if image.content(image.w / 16).is_some_and(small)
        && let Ok(own) = icons::load(com, source, NATIVE)
        && let Some(b) = own.content(0)
    {
        image = own.enlarge(b, image.w);
    }
    Some(if image.w == side {
        image
    } else {
        image.shrink(side, side)
    })
}

/// Tuile pour une application sans icône : couleur tirée du nom, initiale au centre.
fn tile(name: &str, side: usize) -> Image {
    let t = fallback_tile(name.strip_prefix("Client ").unwrap_or(stem(name)));
    let hue = f32::from(t.hue);
    let (top, low) = (hsl(hue, 0.22, 0.36), hsl(hue, 0.24, 0.24));
    let n = side as f32;
    let area = Rect {
        x: n * 0.03,
        y: n * 0.03,
        w: n * 0.94,
        h: n * 0.94,
    };
    let mut out = Image::new(side, side);
    let mut c = out.canvas();
    c.fill(area, n * 0.235, |_, y| {
        color(mix(top, low, y as f32 / n), 1.0)
    });
    let letter = text::mask(&t.letter.to_string(), (n * 0.56) as i32, true);
    let at = |size: usize| (side as i32 - size as i32) / 2;
    c.mask(&letter, at(letter.w), at(letter.h), [255; 3], 1.0);
    out
}

const DIV: i32 = 4;
/// Teinte des surfaces sombres, sans dominante.
const GRAPHITE: Rgb = [17, 17, 19];

/// Réglages du verre selon l'endroit.
#[derive(Clone, Copy)]
pub enum Glass {
    Dock,
    /// Plus opaque : du texte y est posé.
    Panel,
    /// Entre les deux, posé sur le bureau.
    Widget,
    /// Tout l'écran, sans bord lumineux, rendu à demi-taille : il est très flou.
    Full,
}

/// Rectangle à l'écran : gauche, haut, largeur, hauteur.
pub type Place = (i32, i32, usize, usize);

/// Verre Cristal : le fond d'écran flouté et teinté, calculé une fois.
pub fn glass(com: &Com, screen: &Screen, (x, y, w, h): Place, t: &Theme, kind: Glass) -> Image {
    let spread = (64.0 * screen.scale) as i32;
    let f = screen.full;
    let area = [
        (x - spread).max(f[0]),
        (y - spread).max(f[1]),
        (x + w as i32 + spread).min(f[2]),
        (y + h as i32 + spread).min(f[3]),
    ];
    // Surfaces neutres : le fond d'écran se devine, il ne colore pas l'interface.
    let (blur, saturation, dark, light) = match kind {
        Glass::Dock => (9.0, 1.15, (GRAPHITE, 0.58f32), 0.62f32),
        Glass::Panel => (9.0, 1.1, (GRAPHITE, 0.80), 0.84),
        Glass::Widget => (9.0, 1.15, (GRAPHITE, 0.62), 0.70),
        Glass::Full => (10.0, 1.0, ([10, 10, 12], 0.72), 0.66),
    };
    let whole = wall(com, screen);
    let to = |v: i32, max: usize| ((v / DIV).max(0) as usize).min(max);
    let (left, top) = (
        to(area[0] - f[0], whole.w - 1),
        to(area[1] - f[1], whole.h - 1),
    );
    let (right, low) = (
        to(area[2] - f[0], whole.w).max(left + 1),
        to(area[3] - f[1], whole.h).max(top + 1),
    );
    let mut small = Image::new(right - left, low - top);
    for (row, out) in small.px.chunks_exact_mut(right - left).enumerate() {
        out.copy_from_slice(&whole.px[(top + row) * whole.w + left..][..right - left]);
    }
    // Coin réellement copié, aligné sur la grille du fond réduit.
    let area = [f[0] + left as i32 * DIV, f[1] + top as i32 * DIV];
    small.blur((blur * screen.scale).round() as usize);
    let (mut tone, mut amount) = if t.light {
        ([248, 248, 246], light)
    } else {
        dark
    };
    let mut saturation = saturation;
    if !matches!(kind, Glass::Full) {
        match t.glass {
            GlassStyle::Cristal => {}
            GlassStyle::Fume => {
                saturation = 0.9;
                amount = match kind {
                    Glass::Panel => 0.95,
                    _ => 0.86,
                };
            }
            GlassStyle::Halo => {
                tone = mix(tone, t.accent, 0.14);
                amount = amount.max(0.76);
            }
        }
    }
    small.tint(saturation, tone, amount);
    let half = matches!(kind, Glass::Full);
    let (w, h) = if half {
        (w.div_ceil(2), h.div_ceil(2))
    } else {
        (w, h)
    };
    let mut out = Image::new(w, h);
    let d = if half { DIV as f32 / 2.0 } else { DIV as f32 };
    let from = if half {
        ((x - area[0]) / 2, (y - area[1]) / 2)
    } else {
        (x - area[0], y - area[1])
    };
    for py in 0..h {
        let sy = (from.1 as f32 + py as f32 + 0.5) / d - 0.5;
        for px in 0..w {
            let sx = (from.0 as f32 + px as f32 + 0.5) / d - 0.5;
            out.px[py * w + px] = small.stretch(sx, sy);
        }
    }
    out
}

/// Plaque : ombre, fond et filet d'un pixel, à peine plus clair en haut.
/// `from` : coin du verre dans la surface.
pub fn pane(
    c: &mut Canvas,
    r: Rect,
    radius: f32,
    s: &Sizes,
    glass: &Image,
    from: (usize, usize),
    t: &Theme,
) {
    let shade = if t.light { 0.16 } else { 0.36 };
    let under = Rect {
        y: r.y + 4.0 * s.k,
        ..r
    };
    c.shadow(under, radius, s.shadow, shade);
    c.fill(r, radius, |x, y| {
        let row = y.saturating_sub(from.1).min(glass.h - 1);
        glass.px[row * glass.w + x.saturating_sub(from.0).min(glass.w - 1)]
    });
    let (ink, high, low) = if t.light {
        ([0; 3], 0.10, 0.14)
    } else {
        ([255; 3], 0.17, 0.09)
    };
    c.rim(r, radius, s.k.max(1.0), ink, |_, v| {
        high + (low - high) * v.clamp(0.0, 1.0)
    });
}

pub fn bar(c: &mut Canvas, r: Rect, s: &Sizes, glass: &Image, t: &Theme) {
    let radius = (s.icon * 0.14 + 9.0 * s.k).round();
    pane(c, r, radius, s, glass, (0, r.y as usize), t);
}

pub fn separator(c: &mut Canvas, x: f32, bottom: f32, width: f32, s: &Sizes, t: &Theme) {
    let h = s.icon * 0.6;
    let y = bottom - s.icon + (s.icon - h) / 2.0;
    let r = Rect {
        x: x.round(),
        y: y.round(),
        w: width,
        h: h.round(),
    };
    c.fill(r, 0.0, |_, _| color(t.text, 0.14));
}

/// Témoin sous l'icône : tiret si l'application est ouverte, trait coloré si elle est active.
/// Flèche vers le haut, au milieu de la hauteur des icônes.
pub fn arrow(c: &mut Canvas, center: f32, bottom: f32, hot: bool, s: &Sizes, t: &Theme) {
    let (w, h) = (5.0 * s.k, 2.75 * s.k);
    let y = bottom - s.icon / 2.0;
    let line = [(center - w, y + h), (center, y - h), (center + w, y + h)];
    let ink = color(t.text, if hot { 1.0 } else { 0.7 });
    c.ink(&Shape::new().stroke(&line, 1.7 * s.k), ink);
}
/// Bouton de marche et d'arrêt, à la même hauteur que la flèche.
pub fn power(c: &mut Canvas, center: f32, bottom: f32, hot: bool, s: &Sizes, t: &Theme) {
    let side = 17.0 * s.k;
    let (x, y) = (center - side / 2.0, bottom - s.icon / 2.0 - side / 2.0);
    let ink = color(t.text, if hot { 1.0 } else { 0.7 });
    core_portable::glyphs::Glyph::Power.draw(c, x, y, side, ink);
}

/// `mark` : fenêtre active, puis appel à l'attention.
pub fn indicator(
    c: &mut Canvas,
    center: f32,
    bottom: f32,
    (active, calls): (bool, bool),
    s: &Sizes,
    t: &Theme,
) {
    let h = (2.0 * s.k).round().max(2.0);
    let w = (if active || calls { 14.0 } else { 4.0 } * s.k).round();
    let r = Rect {
        x: (center - w / 2.0).round(),
        y: (bottom + 5.0 * s.k).round(),
        w,
        h,
    };
    let ink = if calls {
        color([255, 159, 64], 1.0)
    } else if active {
        color(t.accent, 1.0)
    } else {
        color(t.text, 0.5)
    };
    c.fill(r, h / 2.0, |_, _| ink);
}

pub struct Clock {
    pub time: String,
    masks: (Mask, Mask),
}

impl Clock {
    pub fn now(s: &Sizes) -> Self {
        let (time, date) = text::clock();
        let px = |v: f32| (v * s.k).round() as i32;
        let masks = (
            text::mask(&time, px(14.0), true),
            text::mask(&date, px(11.0), false),
        );
        Self { time, masks }
    }

    pub fn draw(&self, c: &mut Canvas, x: f32, bottom: f32, s: &Sizes, t: &Theme) {
        let r = Rect {
            x,
            y: bottom - s.icon,
            w: s.clock,
            h: s.icon,
        };
        let (a, b) = &self.masks;
        let top = r.y as i32 + (s.icon as i32 - a.h as i32 - b.h as i32) / 2;
        let left = |m: &Mask| (x + (s.clock - m.w as f32) / 2.0) as i32;
        c.mask(a, left(a), top, t.text, 1.0);
        c.mask(b, left(b), top + a.h as i32, t.text, 0.6);
    }
}

pub fn label(c: &mut Canvas, m: &Mask, center: f32, bottom: f32, s: &Sizes) {
    let (w, h) = (m.w as f32 + 20.0 * s.k, m.h as f32 + 10.0 * s.k);
    let x = (center - w / 2.0)
        .clamp(0.0, (c.w as f32 - w).max(0.0))
        .round();
    let r = Rect {
        x,
        y: (bottom - h).max(0.0).round(),
        w,
        h: h.round(),
    };
    c.fill(r, 6.0 * s.k, |_, _| color(GRAPHITE, 0.96));
    c.rim(r, 6.0 * s.k, s.k.max(1.0), [255; 3], |_, _| 0.14);
    c.mask(
        m,
        (r.x + 10.0 * s.k) as i32,
        (r.y + 5.0 * s.k) as i32,
        [255; 3],
        1.0,
    );
}

/// Image d'un morceau sans pochette : l'icône de l'application sur ses propres couleurs.
pub fn stand_in(com: &Com, id: &str, name: &str) -> Image {
    const SIDE: usize = 336;
    let icon = app_image(com, id, name, 208);
    let solid: Vec<u32> = icon.px.iter().copied().filter(|p| p >> 24 > 200).collect();
    let [a, b] = dominant(&solid);
    let (top, low) = (mix(a, GRAPHITE, 0.55), mix(b, GRAPHITE, 0.8));
    let mut out = Image::new(SIDE, SIDE);
    for (i, p) in out.px.iter_mut().enumerate() {
        let v = (i / SIDE + i % SIDE) as f32 / (2 * SIDE) as f32;
        *p = color(mix(top, low, v), 1.0);
    }
    let at = (SIDE - 208) as f32 / 2.0;
    out.canvas().image(&icon, at, at, 208.0, 255);
    out
}
