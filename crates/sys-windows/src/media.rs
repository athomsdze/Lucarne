//! Musique en cours, lue par les événements de Windows. Un seul fil, endormi entre deux.

use crate::wic;
use crate::window::{Wake, wake};
use core_portable::paint::Image;
use core_portable::theme::{Rgb, dominant};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, IStream};
use windows::Win32::System::WinRT::CreateStreamOverRandomAccessStream;
use windows::core::Result;

/// Côté de la pochette gardée en mémoire.
const COVER: usize = 336;
/// Écart entre 1601 et 1970, en centaines de nanosecondes.
const EPOCH: i64 = 116_444_736_000_000_000;

#[derive(Clone)]
pub struct Track {
    pub title: String,
    pub artist: String,
    /// Identité de l'application source.
    pub source: String,
    pub playing: bool,
    pub length: f64,
    /// L'application ne donne ni position ni durée : elles sont lues à l'écran ou comptées ici.
    pub blind: bool,
    /// La position est connue. Faux si le titre jouait déjà avant qu'on le voie.
    pub timed: bool,
    pub can_seek: bool,
    pub cover: Option<Arc<Image>>,
    pub colors: [Rgb; 2],
    position: f64,
    read: Instant,
}

impl Track {
    #[cfg(feature = "snapshot")]
    pub fn example() -> Self {
        let mut m = Image::new(COVER, COVER);
        for (i, p) in m.px.iter_mut().enumerate() {
            let v = (i / COVER * 255 / COVER) as u32;
            *p = 0xFF00_0000 | (90 + v / 2) << 16 | 60 << 8 | (180 - v / 2);
        }
        Self {
            title: "Morceau d'essai".into(),
            artist: "Artiste d'essai".into(),
            source: String::new(),
            playing: true,
            length: 222.0,
            blind: false,
            timed: true,
            can_seek: true,
            colors: dominant(&m.px),
            cover: Some(Arc::new(m)),
            position: 94.0,
            read: Instant::now(),
        }
    }

    /// Position actuelle, en secondes.
    pub fn position(&self) -> f64 {
        let more = if self.playing {
            self.read.elapsed().as_secs_f64()
        } else {
            0.0
        };
        let at = (self.position + more).max(0.0);
        // Durée inconnue : le temps écoulé reste utile.
        if self.length > 1.0 {
            at.min(self.length)
        } else {
            at
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Order {
    Refresh,
    Details,
    Toggle,
    Next,
    Previous,
    Seek(f64),
    /// Position et durée lues à l'écran, à cet instant, pour une application qui les tait.
    Found(f64, f64, Instant),
    /// Passe à l'application suivante qui joue.
    OtherSource,
}

pub struct Media {
    orders: Sender<Order>,
    track: Arc<Mutex<Option<Track>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Media {
    pub fn start() -> std::io::Result<Self> {
        let (orders, inbox) = channel();
        let track = Arc::new(Mutex::new(None));
        let (out, sender) = (track.clone(), orders.clone());
        std::thread::Builder::new()
            .name("musique".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                // SAFETY: fil dédié à la musique, COM reste actif jusqu'à la fin du programme.
                let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                let _ = follow(&inbox, &sender, &out);
            })?;
        Ok(Self { orders, track })
    }

    pub fn track(&self) -> Option<Track> {
        lock(&self.track).clone()
    }

    pub fn order(&self, o: Order) {
        // Sans musique lisible, le fil est terminé et l'ordre n'a aucun effet.
        let _ = self.orders.send(o);
    }
}

fn follow(
    inbox: &Receiver<Order>,
    orders: &Sender<Order>,
    out: &Mutex<Option<Track>>,
) -> Result<()> {
    let manager = Manager::RequestAsync()?.join()?;
    let tell = |o: Order| {
        let s = Mutex::new(orders.clone());
        move || {
            let _ = lock(&s).send(o);
        }
    };
    let changed = tell(Order::Refresh);
    manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
        changed();
        Ok(())
    }))?;
    let changed = tell(Order::Refresh);
    manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        changed();
        Ok(())
    }))?;
    let mut chosen: Option<String> = None;
    let mut watched: Option<(Session, [i64; 3])> = None;
    let mut orders = vec![Order::Refresh];
    loop {
        if orders.contains(&Order::OtherSource) {
            chosen = other(&manager, watched.as_ref().map(|w| &w.0));
        }
        let mut details = orders.contains(&Order::Details);
        // Vérifié à chaque réveil : une application qui se ferme envoie plusieurs signaux mêlés.
        {
            let session = pick(&manager, chosen.as_deref());
            let same = matches!((&session, &watched), (Some(a), Some(b)) if *a == b.0);
            if !same {
                if let Some((old, t)) = watched.take() {
                    let _ = old.RemoveMediaPropertiesChanged(t[0]);
                    let _ = old.RemovePlaybackInfoChanged(t[1]);
                    let _ = old.RemoveTimelinePropertiesChanged(t[2]);
                }
                if let Some(s) = session {
                    let (a, b, c) = (
                        tell(Order::Details),
                        tell(Order::Refresh),
                        tell(Order::Refresh),
                    );
                    let tokens = [
                        s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                            a();
                            Ok(())
                        }))?,
                        s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                            b();
                            Ok(())
                        }))?,
                        s.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                            c();
                            Ok(())
                        }))?,
                    ];
                    watched = Some((s, tokens));
                }
                details = true;
            }
        }
        for (s, order) in watched
            .iter()
            .flat_map(|w| orders.iter().map(|o| (&w.0, *o)))
        {
            match order {
                Order::Toggle => drop(s.TryTogglePlayPauseAsync()),
                Order::Next => drop(s.TrySkipNextAsync()),
                Order::Previous => drop(s.TrySkipPreviousAsync()),
                Order::Seek(at) => {
                    drop(s.TryChangePlaybackPositionAsync((at.max(0.0) * 1e7) as i64))
                }
                _ => {}
            }
        }
        let mut old = lock(out).clone();
        for order in &orders {
            if let (Order::Found(at, length, when), Some(t)) = (*order, &mut old)
                && t.blind
            {
                (t.position, t.length, t.read, t.timed) = (at, length, when, true);
            }
        }
        let new = watched
            .as_ref()
            .and_then(|(s, _)| read(s, old, details).ok())
            // Un navigateur garde parfois une lecture vide, sans vidéo ni musique.
            .filter(|t| !t.title.trim().is_empty());
        *lock(out) = new;
        wake(Wake::Media);
        let Ok(next) = inbox.recv() else {
            return Ok(());
        };
        // Windows envoie souvent plusieurs signaux à la suite : un seul relevé suffit.
        std::thread::sleep(Duration::from_millis(30));
        orders.clear();
        orders.push(next);
        orders.extend(inbox.try_iter());
    }
}

fn pick(manager: &Manager, chosen: Option<&str>) -> Option<Session> {
    let wanted = chosen.and_then(|id| {
        let all = manager.GetSessions().ok()?;
        (0..all.Size().ok()?)
            .filter_map(|i| all.GetAt(i).ok())
            .find(|s| s.SourceAppUserModelId().is_ok_and(|n| n == id))
    });
    wanted.or_else(|| manager.GetCurrentSession().ok())
}

fn other(manager: &Manager, now: Option<&Session>) -> Option<String> {
    let all = manager.GetSessions().ok()?;
    let all: Vec<Session> = (0..all.Size().ok()?)
        .filter_map(|i| all.GetAt(i).ok())
        .collect();
    let at = now
        .and_then(|n| all.iter().position(|s| s == n))
        .map_or(0, |i| i + 1);
    let next = all.get(at % all.len().max(1))?;
    Some(next.SourceAppUserModelId().ok()?.to_string_lossy())
}

fn read(s: &Session, old: Option<Track>, details: bool) -> Result<Track> {
    let info = s.GetPlaybackInfo()?;
    let playing = info.PlaybackStatus()? == Status::Playing;
    let can_seek = info
        .Controls()
        .and_then(|c| c.IsPlaybackPositionEnabled())
        .unwrap_or(false);
    let line = s.GetTimelineProperties()?;
    let seconds = |t: i64| t as f64 / 1e7;
    let mut position = seconds(line.Position()?.duration);
    let length = seconds(line.EndTime()?.duration);
    if playing {
        // La position date du dernier signal de l'application, parfois ancien.
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let now = now.as_nanos() as i64 / 100 + EPOCH;
        let late = seconds(now - line.LastUpdatedTime()?.universal_time);
        if (0.0..86_400.0).contains(&late) {
            position += late;
        }
    }
    let source = s.SourceAppUserModelId()?.to_string_lossy();
    // Sans position donnée par l'application, le temps est compté depuis celui lu à l'écran.
    let blind = length <= 1.0 && line.Position()?.duration == 0;
    let counted = old
        .as_ref()
        .filter(|o| blind && o.source == source)
        .map(|o| (o.title.clone(), o.position(), o.length, o.timed));
    if blind {
        position = 0.0;
    }
    let known = old.filter(|o| !details && o.source == source);
    let base = match known {
        Some(o) => o,
        None => {
            let p = s.TryGetMediaPropertiesAsync()?.join()?;
            let cover = p.Thumbnail().ok().and_then(|r| {
                let stream = r.OpenReadAsync().ok()?.join().ok()?;
                // SAFETY: le flux reste vivant pendant toute la lecture.
                let stream: IStream =
                    unsafe { CreateStreamOverRandomAccessStream(&stream) }.ok()?;
                wic::from_stream(&stream, COVER, COVER).ok()
            });
            let colors = cover.as_ref().map_or(dominant(&[]), |c| dominant(&c.px));
            Track {
                title: p.Title()?.to_string_lossy(),
                artist: p.Artist()?.to_string_lossy(),
                source,
                playing,
                length,
                blind,
                timed: true,
                can_seek,
                cover: cover.map(Arc::new),
                colors,
                position,
                read: Instant::now(),
            }
        }
    };
    let (mut length, mut timed) = (length, true);
    if blind {
        match counted {
            Some((title, at, long, known)) if title == base.title => {
                (position, length, timed) = (at, long, known);
            }
            // Un nouveau titre peut reprendre au milieu : sa position reste à lire.
            _ => timed = false,
        }
    }
    Ok(Track {
        playing,
        length,
        blind,
        timed,
        can_seek,
        position,
        read: Instant::now(),
        ..base
    })
}
