//! Volume de sortie et écoute de ce que le PC joue. Jamais le microphone.

use crate::apps::Com;
use crate::window::{Wake, wake};
use crate::windows_list::process_identity;
use std::collections::HashMap;
use std::time::Instant;
use windows::Win32::Foundation::{CloseHandle, HANDLE, PROPERTYKEY, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE,
    DEVICE_STATE_ACTIVE, EDataFlow, ERole, IAudioCaptureClient, IAudioClient,
    IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, IMMNotificationClient,
    IMMNotificationClient_Impl, ISimpleAudioVolume, MMDeviceEnumerator, WAVEFORMATEX, eConsole,
    eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent};
use windows::Win32::UI::WindowsAndMessaging::{MsgWaitForMultipleObjects, QS_ALLINPUT};
use windows::core::{Interface, PCWSTR, Result, implement};

pub const RATE: u32 = 48_000;

#[implement(IAudioEndpointVolumeCallback)]
struct OnVolume;

impl IAudioEndpointVolumeCallback_Impl for OnVolume_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        wake(Wake::Volume);
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct OnDevice;

impl IMMNotificationClient_Impl for OnDevice_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eConsole {
            wake(Wake::Device);
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

/// Volume du périphérique de sortie par défaut.
pub struct Volume {
    devices: IMMDeviceEnumerator,
    on_device: IMMNotificationClient,
    output: Option<(IAudioEndpointVolume, IAudioEndpointVolumeCallback)>,
}

impl Volume {
    pub fn new(_com: &Com) -> Result<Self> {
        // SAFETY: COM est actif ; l'abonnement est retiré par `Drop`.
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)?;
            let on_device: IMMNotificationClient = OnDevice.into();
            devices.RegisterEndpointNotificationCallback(&on_device)?;
            let mut v = Self {
                devices,
                on_device,
                output: None,
            };
            v.reopen();
            Ok(v)
        }
    }

    /// Après un changement de haut-parleurs ou de casque.
    pub fn reopen(&mut self) {
        self.close();
        // SAFETY: interfaces comptées ; l'abonnement est retiré par `close`.
        self.output = unsafe {
            self.devices
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .and_then(|d| d.Activate::<IAudioEndpointVolume>(CLSCTX_INPROC_SERVER, None))
                .and_then(|v| {
                    let on: IAudioEndpointVolumeCallback = OnVolume.into();
                    v.RegisterControlChangeNotify(&on)?;
                    Ok((v, on))
                })
                .ok()
        };
    }

    fn close(&mut self) {
        if let Some((v, on)) = self.output.take() {
            // SAFETY: abonnement pris par `reopen`, retiré une seule fois.
            let _ = unsafe { v.UnregisterControlChangeNotify(&on) };
        }
    }

    /// Niveau de 0 à 1 et silence. `None` sans périphérique de sortie.
    pub fn get(&self) -> Option<(f32, bool)> {
        let v = &self.output.as_ref()?.0;
        // SAFETY: simples lectures.
        unsafe {
            Some((
                v.GetMasterVolumeLevelScalar().ok()?,
                v.GetMute().ok()?.as_bool(),
            ))
        }
    }

    /// Un casque sans fil rallumé rend l'ancien accès muet : il est alors rouvert.
    fn refresh(&mut self) {
        if self.get().is_none() {
            self.reopen();
        }
    }

    pub fn set(&mut self, level: f32) {
        self.refresh();
        if let Some((v, _)) = &self.output {
            // SAFETY: valeur bornée, aucun contexte.
            unsafe {
                let _ = v.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null());
                let _ = v.SetMute(false, std::ptr::null());
            }
        }
    }

    pub fn toggle_mute(&mut self) {
        self.refresh();
        if let (Some((v, _)), Some((_, mute))) = (&self.output, self.get()) {
            // SAFETY: aucun contexte.
            let _ = unsafe { v.SetMute(!mute, std::ptr::null()) };
        }
    }
}

impl Drop for Volume {
    fn drop(&mut self) {
        self.close();
        // SAFETY: abonnement pris par `new`, retiré une seule fois.
        let _ = unsafe {
            self.devices
                .UnregisterEndpointNotificationCallback(&self.on_device)
        };
    }
}

/// Son d'une seule application, comme dans le mélangeur de Windows.
#[derive(Default)]
pub struct AppSound {
    sessions: Vec<ISimpleAudioVolume>,
    found: Option<Instant>,
}

impl AppSound {
    /// Cherche le son des programmes `names` (noms de fichier en minuscules) sur toutes les sorties.
    pub fn find(&mut self, volume: &Volume, names: &[String]) {
        self.sessions.clear();
        self.found = Some(Instant::now());
        if names.is_empty() {
            return;
        }
        let all = sessions(&volume.devices).unwrap_or_default();
        let is = |pid: u32| {
            let exe = process_identity(pid).1.to_lowercase();
            names.iter().any(|n| exe.rsplit('\\').next() == Some(n))
        };
        let mut own: Vec<_> = all.iter().filter(|s| is(s.0)).collect();
        if own.is_empty() {
            // Le son sort parfois d'un programme lancé par l'application.
            let parents = parents();
            own = all
                .iter()
                .filter(|s| {
                    let up = |p: &u32| parents.get(p).copied();
                    std::iter::successors(up(&s.0), up).take(4).any(is)
                })
                .collect();
        }
        self.sessions = own.into_iter().map(|s| s.1.clone()).collect();
    }

    /// La recherche date : le son a pu changer de programme ou de sortie.
    pub fn old(&self) -> bool {
        self.found.is_none_or(|t| t.elapsed().as_secs() >= 2)
    }

    /// Niveau de 0 à 1 et silence. `None` si l'application n'a pas de son ouvert.
    pub fn get(&self) -> Option<(f32, bool)> {
        self.sessions.iter().find_map(|s| {
            // SAFETY: simples lectures.
            unsafe { Some((s.GetMasterVolume().ok()?, s.GetMute().ok()?.as_bool())) }
        })
    }

    /// `false` si rien n'a pu être réglé.
    pub fn set(&self, level: f32) -> bool {
        let mut done = false;
        for s in &self.sessions {
            // SAFETY: valeur bornée, aucun contexte.
            unsafe {
                done |= s
                    .SetMasterVolume(level.clamp(0.0, 1.0), std::ptr::null())
                    .is_ok();
                let _ = s.SetMute(false, std::ptr::null());
            }
        }
        done
    }

    pub fn toggle_mute(&self) -> bool {
        let Some((_, mute)) = self.get() else {
            return false;
        };
        for s in &self.sessions {
            // SAFETY: aucun contexte.
            let _ = unsafe { s.SetMute(!mute, std::ptr::null()) };
        }
        true
    }
}

fn sessions(devices: &IMMDeviceEnumerator) -> Result<Vec<(u32, ISimpleAudioVolume)>> {
    let mut all = vec![];
    // SAFETY: COM est actif sur ce fil ; interfaces comptées, indices bornés par `GetCount`.
    unsafe {
        let outputs = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for i in 0..outputs.GetCount()? {
            let Ok(list) = outputs
                .Item(i)
                .and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_INPROC_SERVER, None))
                .and_then(|m| m.GetSessionEnumerator())
            else {
                continue;
            };
            for j in 0..list.GetCount().unwrap_or(0) {
                let Ok(s) = list.GetSession(j) else { continue };
                let pid = s.cast::<IAudioSessionControl2>()?.GetProcessId();
                if let (Ok(pid), Ok(v)) = (pid, s.cast()) {
                    all.push((pid, v));
                }
            }
        }
    }
    Ok(all)
}

/// Programme qui a lancé chaque programme.
fn parents() -> HashMap<u32, u32> {
    let mut all = HashMap::new();
    let mut e = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: structure locale à la taille annoncée ; la poignée est refermée une seule fois.
    unsafe {
        if let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut more = Process32FirstW(list, &mut e).is_ok();
            while more {
                all.insert(e.th32ProcessID, e.th32ParentProcessID);
                more = Process32NextW(list, &mut e).is_ok();
            }
            let _ = CloseHandle(list);
        }
    }
    all
}

/// Réveille un fil endormi.
pub struct Signal(HANDLE);

// SAFETY: une poignée d'événement s'utilise depuis n'importe quel fil.
unsafe impl Send for Signal {}
// SAFETY: idem, `SetEvent` et l'attente sont sûrs en parallèle.
unsafe impl Sync for Signal {}

impl Signal {
    pub fn new() -> Result<Self> {
        // SAFETY: événement anonyme, fermé par `Drop`.
        unsafe { CreateEventW(None, false, false, PCWSTR::null()) }.map(Self)
    }

    pub fn ring(&self) {
        // SAFETY: la poignée est valide tant que `self` existe.
        let _ = unsafe { SetEvent(self.0) };
    }
}

impl Drop for Signal {
    fn drop(&mut self) {
        // SAFETY: poignée ouverte par `new`, fermée une seule fois.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// À appeler une fois au début d'un fil de travail.
pub fn worker_com() {
    // SAFETY: COM reste actif jusqu'à la fin de ce fil.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

/// Dort jusqu'à un son, un signal ou un message de fenêtre. `ms` : durée maximale.
pub fn sleep_until(signal: &Signal, capture: Option<&Capture>, ms: Option<u32>) {
    let mut all = vec![signal.0];
    all.extend(capture.map(|c| c.ready.0));
    // SAFETY: poignées valides pendant l'attente.
    let r = unsafe {
        MsgWaitForMultipleObjects(Some(&all), false, ms.unwrap_or(INFINITE), QS_ALLINPUT)
    };
    if r.0 > WAIT_OBJECT_0.0 + 64 && r.0 != 258 {
        // Attente impossible : une pause évite de tourner à vide.
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// Écoute en boucle de la sortie par défaut.
pub struct Capture {
    client: IAudioClient,
    reader: IAudioCaptureClient,
    ready: Signal,
}

impl Capture {
    pub fn new() -> Result<Self> {
        let format = WAVEFORMATEX {
            wFormatTag: 3, // nombres à virgule
            nChannels: 2,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * 8,
            nBlockAlign: 8,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        let flags = AUDCLNT_STREAMFLAGS_LOOPBACK
            | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
            | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
            | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        // SAFETY: COM est actif sur ce fil ; le format local est copié pendant l'appel.
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)?;
            let output = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let client: IAudioClient = output.Activate(CLSCTX_INPROC_SERVER, None)?;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 1_000_000, 0, &format, None)?;
            let ready = Signal::new()?;
            client.SetEventHandle(ready.0)?;
            let reader = client.GetService()?;
            client.Start()?;
            Ok(Self {
                client,
                reader,
                ready,
            })
        }
    }

    /// Transmet les échantillons reçus, gauche et droite mélangés. Erreur : périphérique parti.
    pub fn drain(&self, mut each: impl FnMut(f32)) -> Result<bool> {
        let mut any = false;
        // SAFETY: Windows garantit `count` trames de deux nombres jusqu'à `ReleaseBuffer`.
        unsafe {
            while self.reader.GetNextPacketSize()? > 0 {
                let (mut data, mut count, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.reader
                    .GetBuffer(&mut data, &mut count, &mut flags, None, None)?;
                if !data.is_null() {
                    let all = std::slice::from_raw_parts(data.cast::<f32>(), count as usize * 2);
                    let silent = flags & 2 != 0;
                    for f in all.as_chunks::<2>().0 {
                        each(if silent { 0.0 } else { (f[0] + f[1]) / 2.0 });
                    }
                    any = true;
                }
                self.reader.ReleaseBuffer(count)?;
            }
        }
        Ok(any)
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        // SAFETY: flux démarré par `new`.
        let _ = unsafe { self.client.Stop() };
    }
}
