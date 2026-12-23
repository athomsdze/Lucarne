//! Visualiseur : écoute la sortie audio et dessine, sur un fil à lui seul.

use core_portable::paint::Image;
use core_portable::scenes::{Beat, COVER_PALETTE, Scenes, Style, cover_palette, fade, palette};
use core_portable::settings::Settings;
use core_portable::spectrum::{Analyzer, BANDS, Tuning};
use core_portable::theme::Rgb;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use sys_windows::desktop::Backdrop;
use sys_windows::screen::Bounds;
use sys_windows::sound::{Capture, RATE, Signal, sleep_until, worker_com};
use sys_windows::wallpaper;
use sys_windows::window::{Wake, wake};

const SILENCE: Duration = Duration::from_secs(3);
const RETRY: Duration = Duration::from_secs(2);
/// Durée d'apparition et de disparition, en secondes.
const FADE: f32 = 0.7;
/// Écart entre deux envois de l'image entière.
const REFRESH: Duration = Duration::from_secs(1);
/// Cadence quand seule l'île a besoin du son.
const LISTEN: Duration = Duration::from_millis(45);

#[derive(Clone, Copy, PartialEq)]
pub struct Config {
    pub style: Style,
    pub colors: [Rgb; 4],
    pub fps: u32,
    pub tuning: Tuning,
    /// Garder le fond d'écran de l'utilisateur sous la scène.
    pub over: bool,
    /// La scène est visible.
    pub draw: bool,
    /// L'île montre le son. Sans dessin ni écoute, tout s'arrête.
    pub listen: bool,
}

impl Config {
    pub fn new(s: &Settings, accent: Rgb, cover: Option<[Rgb; 2]>) -> Self {
        let i = s.look.scene.palette;
        let colors = match cover {
            Some(c) if i == COVER_PALETTE => cover_palette(c),
            _ => palette(i, accent),
        };
        Self {
            style: s.look.scene,
            colors,
            fps: s.fps,
            tuning: Tuning {
                gain: s.gain,
                smooth: s.smooth,
                eq: s.eq,
            },
            over: s.visual_over,
            draw: false,
            listen: false,
        }
    }
}

struct Shared {
    signal: Signal,
    config: Mutex<Config>,
    stop: AtomicBool,
    reopen: AtomicBool,
    ended: AtomicBool,
    wall: AtomicBool,
    /// Dernières hauteurs entendues ; vide en silence.
    bands: Mutex<Option<[f32; BANDS]>>,
}

impl Shared {
    fn config(&self) -> MutexGuard<'_, Config> {
        self.config.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// S'arrête et rend toute sa mémoire quand cette valeur disparaît.
pub struct Visual {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Visual {
    pub fn start(
        screen: Bounds,
        full: bool,
        config: Config,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let shared = Arc::new(Shared {
            signal: Signal::new()?,
            config: Mutex::new(config),
            stop: AtomicBool::new(false),
            reopen: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            wall: AtomicBool::new(false),
            bands: Mutex::new(None),
        });
        let inner = shared.clone();
        let thread = std::thread::Builder::new()
            .name("visualiseur".into())
            .stack_size(512 * 1024)
            .spawn(move || {
                worker_com();
                run(&inner, screen, full);
                inner.ended.store(true, Ordering::Relaxed);
                wake(Wake::Job);
            })?;
        Ok(Self {
            shared,
            thread: Some(thread),
        })
    }

    pub fn configure(&self, c: Config) {
        let mut now = self.shared.config();
        if *now != c {
            *now = c;
            drop(now);
            self.shared.signal.ring();
        }
    }

    /// Le casque ou les haut-parleurs ont changé.
    pub fn new_device(&self) {
        self.shared.reopen.store(true, Ordering::Relaxed);
        self.shared.signal.ring();
    }

    /// Le fond d'écran a changé : à relire.
    pub fn new_wall(&self) {
        self.shared.wall.store(true, Ordering::Relaxed);
    }

    pub fn bands(&self) -> Option<[f32; BANDS]> {
        *self.shared.bands.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// L'utilisateur a quitté la vue, ou l'Explorateur a redémarré.
    pub fn ended(&self) -> bool {
        self.shared.ended.load(Ordering::Relaxed)
    }
}

impl Drop for Visual {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.shared.signal.ring();
        if let Some(t) = self.thread.take() {
            // Une panique du fil a déjà arrêté le programme : rien à récupérer.
            let _ = t.join();
        }
    }
}

fn run(shared: &Shared, screen: Bounds, full: bool) {
    let mut window: Option<Backdrop> = None;
    // Un point calculé par point d'écran. Rendue pendant les silences : 8 Mo en 1920 x 1080.
    let size = (
        (screen[2] - screen[0]).max(1) as usize,
        (screen[3] - screen[1]).max(1) as usize,
    );
    let mut image = Image::default();
    let mut back = Image::default();
    let mut scenes = Scenes::default();
    let mut analyzer = Analyzer::new(RATE as f32);
    let mut capture: Option<Capture> = None;
    let mut tried: Option<Instant> = None;
    let mut last = Instant::now();
    let mut heard = Instant::now();
    let mut shown = false;
    let mut whole = Instant::now();
    // De 0, seul le fond d'écran, à 1, la scène entière.
    let mut presence = 0.0f32;
    let mut colors = shared.config().colors.map(|c| c.map(f32::from));
    while !shared.stop.load(Ordering::Relaxed) && window.as_ref().is_none_or(Backdrop::pump) {
        let c = *shared.config();
        if c.draw && window.is_none() {
            let Ok(w) = Backdrop::new(screen, full) else {
                return;
            };
            window = Some(w);
        }
        if shared.reopen.swap(false, Ordering::Relaxed) {
            (capture, tried) = (None, None);
        }
        if shared.wall.swap(false, Ordering::Relaxed) && !back.px.is_empty() {
            back = wallpaper::whole(screen);
            scenes.restart();
        }
        if !c.draw && !c.listen {
            capture = None;
        } else if capture.is_none() && tried.is_none_or(|t| t.elapsed() > RETRY) {
            capture = Capture::new().ok();
            tried = Some(Instant::now());
            heard = Instant::now() - SILENCE;
        }
        if let Some(input) = &capture {
            let mut loud = false;
            let ok = input.drain(|s| {
                loud |= s.abs() > 1e-4;
                analyzer.feed(std::iter::once(s));
            });
            if ok.is_err() {
                capture = None;
            }
            if loud {
                heard = Instant::now();
            }
        }
        let active = capture.is_some() && heard.elapsed() < SILENCE;
        // Après la musique, la scène s'éteint en douceur au lieu de disparaître.
        let fading = c.draw && shown && !full && !active;
        let period = if c.draw {
            Duration::from_secs(1) / c.fps
        } else {
            LISTEN
        };
        if c.draw && full && !shown || (active || fading) && last.elapsed() >= period {
            let elapsed = last.elapsed().as_secs_f32().min(0.1);
            last = Instant::now();
            if heard.elapsed() > Duration::from_millis(150) {
                // Sans son, Windows n'envoie plus rien : les barres redescendent.
                analyzer.feed(std::iter::repeat_n(0.0, (elapsed * RATE as f32) as usize));
            }
            analyzer.update(elapsed, &c.tuning);
            if let Ok(mut b) = shared.bands.lock() {
                *b = active.then_some(analyzer.bands);
            }
            if let Some(window) = window.as_ref().filter(|_| c.draw) {
                if image.px.is_empty() {
                    scenes.restart();
                    image = Image::new(size.0, size.1);
                    if !full {
                        back = wallpaper::whole(screen);
                    }
                }
                let step = elapsed / FADE;
                presence = if full {
                    1.0
                } else {
                    (presence + if active { step } else { -step }).clamp(0.0, 1.0)
                };
                // D'un morceau à l'autre, les couleurs glissent.
                let ease = (elapsed * 2.5).min(1.0);
                for (now, to) in colors.iter_mut().zip(c.colors) {
                    for (now, to) in now.iter_mut().zip(to) {
                        *now += (f32::from(to) - *now) * ease;
                    }
                }
                let top = scenes.draw(
                    &mut image.canvas(),
                    &c.style,
                    colors.map(|c| c.map(|v| v.round() as u8)),
                    (c.over && !full).then_some(&back),
                    Beat {
                        bands: &analyzer.bands,
                        beat: analyzer.beat,
                        elapsed,
                    },
                );
                if presence < 1.0 && back.px.len() == image.px.len() {
                    let from = top * image.w;
                    let a = (presence * 255.0) as u32;
                    fade(&mut image.px[from..], &back.px[from..], a);
                }
                if !shown {
                    window.show(full);
                    shown = true;
                    whole = Instant::now() - REFRESH;
                }
                // Windows oublie ce qui est dessiné dans une fenêtre cachée : tout est renvoyé à
                // l'apparition, puis de temps en temps si le bureau a été redessiné.
                let all = whole.elapsed() >= REFRESH;
                window.present(&image, if all { 0 } else { top });
                if all {
                    whole = Instant::now();
                }
            }
        }
        if !active && let Ok(mut b) = shared.bands.lock() {
            *b = None;
        }
        if shown && !full && (!c.draw || !active && presence == 0.0) {
            if let Some(w) = &window {
                w.hide();
            }
            (shown, presence) = (false, 0.0);
            (image, back) = (Image::default(), Image::default());
        }
        let wait = if active || fading && shown {
            Some(period.saturating_sub(last.elapsed()).as_millis().max(1) as u32)
        } else if (c.draw || c.listen) && capture.is_none() {
            Some(RETRY.as_millis() as u32)
        } else {
            None
        };
        // Pendant la musique, la cadence suffit ; en silence, seul un nouveau son réveille.
        let idle = capture.as_ref().filter(|_| !active && !(fading && shown));
        sleep_until(&shared.signal, idle, wait);
    }
}
