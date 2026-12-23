//! État du PC : processeur, mémoire, disque, réseau, batterie, heure, clavier, luminosité.

use crate::window::{Wake, wake};
use core_portable::date::Moment;
use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, PHYSICAL_MONITOR, SetMonitorBrightness,
};
use windows::Win32::Foundation::{ERROR_SUCCESS, FILETIME, HANDLE, POINT, SYSTEMTIME};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint};
use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetIfTable2, GetNetworkConnectivityHint, MIB_IF_TABLE2,
    NotifyNetworkConnectivityHintChange,
};
use windows::Win32::Networking::WinSock::{
    NL_NETWORK_CONNECTIVITY_HINT, NetworkConnectivityLevelHintConstrainedInternetAccess,
    NetworkConnectivityLevelHintInternetAccess,
};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{
    GetLocalTime, GetSystemTime, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::Win32::System::Time::{
    DYNAMIC_TIME_ZONE_INFORMATION, EnumDynamicTimeZoneInformation,
    SystemTimeToTzSpecificLocalTimeEx,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
use windows::core::w;

fn moment(t: SYSTEMTIME) -> Moment {
    Moment {
        year: i32::from(t.wYear),
        month: t.wMonth.into(),
        day: t.wDay.into(),
        hour: t.wHour.into(),
        minute: t.wMinute.into(),
        second: t.wSecond.into(),
    }
}

pub fn now() -> Moment {
    // SAFETY: aucun paramètre.
    moment(unsafe { GetLocalTime() })
}

/// Fuseau horaire de Windows, heure d'été comprise.
pub struct Zone(Box<DYNAMIC_TIME_ZONE_INFORMATION>);

impl Zone {
    /// Lit la liste de Windows en une fois ; un nom inconnu donne `None`.
    pub fn find(keys: &[String]) -> Vec<Option<Self>> {
        let mut out: Vec<Option<Self>> = keys.iter().map(|_| None).collect();
        let mut z = DYNAMIC_TIME_ZONE_INFORMATION::default();
        for i in 0.. {
            // SAFETY: structure locale, remplie à chaque appel ; un index trop grand arrête la boucle.
            if unsafe { EnumDynamicTimeZoneInformation(i, &mut z) } != ERROR_SUCCESS.0 {
                break;
            }
            let n = z.TimeZoneKeyName.iter().position(|c| *c == 0).unwrap_or(0);
            let name = String::from_utf16_lossy(&z.TimeZoneKeyName[..n]);
            for (o, k) in out.iter_mut().zip(keys) {
                if *k == name {
                    *o = Some(Self(Box::new(z)));
                }
            }
        }
        out
    }

    pub fn now(&self) -> Moment {
        let mut local = SYSTEMTIME::default();
        // SAFETY: structures locales complètes.
        unsafe {
            let _ = SystemTimeToTzSpecificLocalTimeEx(Some(&*self.0), &GetSystemTime(), &mut local);
        }
        moment(local)
    }
}

/// Heure universelle vers l'heure locale, pour les calendriers.
pub fn to_local(m: Moment) -> Moment {
    let t = SYSTEMTIME {
        wYear: m.year as u16,
        wMonth: m.month as u16,
        wDay: m.day as u16,
        wHour: m.hour as u16,
        wMinute: m.minute as u16,
        ..Default::default()
    };
    let mut local = t;
    // SAFETY: structures locales complètes ; sans fuseau, celui de Windows est utilisé.
    let _ = unsafe { SystemTimeToTzSpecificLocalTimeEx(None, &t, &mut local) };
    moment(local)
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Load {
    /// De 0 à 1.
    pub cpu: f32,
    /// Utilisée et totale, en octets.
    pub memory: (u64, u64),
    pub disk: (u64, u64),
    /// Octets par seconde reçus et envoyés.
    pub network: f32,
}

#[derive(Default)]
pub struct Meter {
    times: [u64; 2],
    bytes: Option<(u64, std::time::Instant)>,
}

impl Meter {
    /// Compare au relevé précédent. Le premier relevé donne 0 pour le processeur et le réseau.
    pub fn read(&mut self) -> Load {
        let mut out = Load::default();
        let (mut idle, mut kernel, mut user) = Default::default();
        let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
        let mut m = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        let (mut total, mut free) = (0, 0);
        // SAFETY: variables locales de la bonne taille.
        unsafe {
            if GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_ok() {
                // Le temps « noyau » de Windows contient déjà le repos.
                let now = [ticks(idle), ticks(kernel) + ticks(user)];
                let all = now[1].saturating_sub(self.times[1]);
                if self.times[1] > 0 && all > 0 {
                    out.cpu = 1.0 - now[0].saturating_sub(self.times[0]) as f32 / all as f32;
                }
                self.times = now;
            }
            if GlobalMemoryStatusEx(&mut m).is_ok() {
                out.memory = (m.ullTotalPhys - m.ullAvailPhys, m.ullTotalPhys);
            }
            if GetDiskFreeSpaceExW(w!("C:\\"), None, Some(&mut total), Some(&mut free)).is_ok() {
                out.disk = (total - free, total);
            }
        }
        let (now, bytes) = (std::time::Instant::now(), network_bytes());
        if let Some((old, at)) = self.bytes {
            let s = (now - at).as_secs_f32().max(0.1);
            out.network = bytes.saturating_sub(old) as f32 / s;
        }
        self.bytes = Some((bytes, now));
        out.cpu = out.cpu.clamp(0.0, 1.0);
        out
    }
}

fn network_bytes() -> u64 {
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    // SAFETY: la table annonce son nombre de lignes et est libérée après lecture.
    unsafe {
        if GetIfTable2(&mut table) != ERROR_SUCCESS || table.is_null() {
            return 0;
        }
        let rows = std::slice::from_raw_parts(
            (&raw const (*table).Table)
                .cast::<windows::Win32::NetworkManagement::IpHelper::MIB_IF_ROW2>(),
            (*table).NumEntries as usize,
        );
        // Bit 0 : carte physique. Les cartes virtuelles compteraient deux fois les mêmes octets.
        let sum = rows
            .iter()
            .filter(|r| r.InterfaceAndOperStatusFlags._bitfield & 1 != 0)
            .map(|r| r.InOctets + r.OutOctets)
            .sum();
        FreeMibTable(table.cast());
        sum
    }
}

/// Pourcentage et charge en cours. `None` sur un PC sans batterie.
pub fn battery() -> Option<(u8, bool)> {
    let mut s = SYSTEM_POWER_STATUS::default();
    // SAFETY: structure locale.
    unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
    (s.BatteryFlag & 128 == 0 && s.BatteryLifePercent <= 100)
        .then_some((s.BatteryLifePercent, s.ACLineStatus == 1))
}

pub fn online() -> bool {
    let mut hint = NL_NETWORK_CONNECTIVITY_HINT::default();
    // SAFETY: structure locale.
    let ok = unsafe { GetNetworkConnectivityHint(&mut hint) } == ERROR_SUCCESS;
    ok && [
        NetworkConnectivityLevelHintInternetAccess,
        NetworkConnectivityLevelHintConstrainedInternetAccess,
    ]
    .contains(&hint.ConnectivityLevel)
}

/// Signale chaque changement de connexion jusqu'à la fin du programme.
pub fn watch_network() {
    unsafe extern "system" fn changed(
        _: *const core::ffi::c_void,
        _: NL_NETWORK_CONNECTIVITY_HINT,
    ) {
        wake(Wake::Network);
    }
    let mut handle = HANDLE::default();
    // SAFETY: fonction statique, aucun contexte.
    let _ = unsafe { NotifyNetworkConnectivityHintChange(Some(changed), None, 0, &mut handle) };
}

/// Langue du clavier de la fenêtre active, si plusieurs claviers sont installés.
pub fn keyboard() -> Option<&'static str> {
    // SAFETY: lectures simples.
    let id = unsafe {
        if GetKeyboardLayoutList(None) < 2 {
            return None;
        }
        GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None)).0 as usize
    };
    Some(match id & 0x3FF {
        0x09 => "EN",
        0x0A => "ES",
        0x0C => "FR",
        0x07 => "DE",
        0x10 => "IT",
        0x16 => "PT",
        0x01 => "AR",
        0x19 => "RU",
        0x11 => "JA",
        0x04 => "ZH",
        _ => return None,
    })
}

/// Ouvre les écrans physiques de l'écran principal. Lent : à appeler hors du fil d'affichage.
fn with_monitor<T>(f: impl FnOnce(HANDLE) -> Option<T>) -> Option<T> {
    // SAFETY: le tableau a la taille annoncée par Windows ; il est rendu après usage.
    unsafe {
        let m = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut n = 0;
        GetNumberOfPhysicalMonitorsFromHMONITOR(m, &mut n).ok()?;
        let mut all = vec![PHYSICAL_MONITOR::default(); n as usize];
        GetPhysicalMonitorsFromHMONITOR(m, &mut all).ok()?;
        let out = all.first().and_then(|p| {
            let handle = p.hPhysicalMonitor;
            f(handle)
        });
        let _ = DestroyPhysicalMonitors(&all);
        out
    }
}

/// Luminosité de 0 à 1, si l'écran accepte ce réglage.
pub fn brightness() -> Option<f32> {
    with_monitor(|h| {
        let (mut min, mut now, mut max) = (0, 0, 0);
        // SAFETY: variables locales.
        let ok = unsafe { GetMonitorBrightness(h, &mut min, &mut now, &mut max) } != 0;
        (ok && max > min).then(|| (now - min) as f32 / (max - min) as f32)
    })
}

pub fn set_brightness(v: f32) {
    with_monitor(|h| {
        let (mut min, mut now, mut max) = (0, 0, 0);
        // SAFETY: variables locales ; la valeur reste entre les limites lues.
        unsafe {
            if GetMonitorBrightness(h, &mut min, &mut now, &mut max) != 0 && max > min {
                let v = min as f32 + v.clamp(0.0, 1.0) * (max - min) as f32;
                SetMonitorBrightness(h, v.round() as u32);
            }
        }
        Some(())
    });
}
