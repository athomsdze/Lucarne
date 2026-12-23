//! Fichiers récents, témoins micro et caméra, lancement avec Windows, choix d'un fichier.

use crate::apps::Com;
use crate::take_string;
use crate::window::{Wake, wake};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_Link_TargetParsingPath};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, KEY_READ, REG_NOTIFY_CHANGE_LAST_SET, REG_SZ,
    RRF_RT_REG_BINARY, RRF_RT_REG_QWORD, RRF_RT_REG_SZ, RegCloseKey, RegDeleteKeyValueW,
    RegEnumKeyExW, RegGetValueW, RegNotifyChangeKeyValue, RegOpenKeyExW, RegSetKeyValueW,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Downloads, FOLDERID_Pictures, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog,
    IShellItem2, KF_FLAG_DEFAULT, SHCreateItemFromParsingName, SHGetKnownFolderPath,
    SIGDN_FILESYSPATH,
};
use windows::core::{GUID, HSTRING, PCWSTR, PWSTR, w};

const CONSENT: &str =
    r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";
const TASKBAND: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Taskband";
const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_NAME: PCWSTR = w!("Lucarne");

/// Fichiers ouverts récemment : nom affiché et raccourci, du plus récent au plus ancien.
pub fn recent_files() -> Vec<(String, PathBuf)> {
    let Some(base) = std::env::var_os("APPDATA") else {
        return vec![];
    };
    let dir = PathBuf::from(base).join(r"Microsoft\Windows\Recent");
    let mut all: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| {
            let path = f.path();
            let name = path.file_name()?.to_str()?.strip_suffix(".lnk")?.to_owned();
            // Un nom sans extension désigne un dossier ou une adresse.
            name.contains('.').then_some(())?;
            Some((f.metadata().ok()?.modified().ok()?, name, path))
        })
        .collect();
    all.sort_by_key(|f| std::cmp::Reverse(f.0));
    all.into_iter().take(150).map(|f| (f.1, f.2)).collect()
}

struct Key(HKEY);

impl Key {
    fn open(path: &str, notify: bool) -> Option<Self> {
        let mut key = HKEY::default();
        let access = if notify { KEY_NOTIFY } else { KEY_READ };
        // SAFETY: chaîne vivante pendant l'appel ; la clé est fermée par `Drop`.
        let r = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                &HSTRING::from(path),
                None,
                access,
                &mut key,
            )
        };
        (r == ERROR_SUCCESS).then_some(Self(key))
    }

    fn children(&self) -> Vec<String> {
        let mut out = Vec::new();
        for i in 0..512 {
            let mut name = [0u16; 256];
            let mut n = name.len() as u32;
            // SAFETY: la taille annoncée est celle du tampon local.
            let r = unsafe {
                RegEnumKeyExW(
                    self.0,
                    i,
                    Some(PWSTR(name.as_mut_ptr())),
                    &mut n,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if r != ERROR_SUCCESS {
                break;
            }
            out.push(String::from_utf16_lossy(&name[..n as usize]));
        }
        out
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: clé ouverte par `open`, fermée une seule fois.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

fn in_use(kind: &str) -> bool {
    let root = format!(r"{CONSENT}\{kind}");
    [root.clone(), format!(r"{root}\NonPackaged")]
        .iter()
        .any(|path| {
            let Some(key) = Key::open(path, false) else {
                return false;
            };
            key.children().iter().any(|app| {
                let (mut stop, mut size) = (u64::MAX, 8u32);
                // SAFETY: tampon de 8 octets, seul un entier de 64 bits est accepté.
                let r = unsafe {
                    RegGetValueW(
                        key.0,
                        &HSTRING::from(app.as_str()),
                        w!("LastUsedTimeStop"),
                        RRF_RT_REG_QWORD,
                        None,
                        Some((&raw mut stop).cast()),
                        Some(&mut size),
                    )
                };
                // Zéro : l'application n'a pas encore fini de s'en servir.
                r == ERROR_SUCCESS && stop == 0
            })
        })
}

/// Micro et caméra utilisés par une application en ce moment. Lecture seule.
pub fn privacy() -> (bool, bool) {
    (in_use("microphone"), in_use("webcam"))
}

/// Raccourci épinglé à la barre de Windows.
pub struct Link {
    /// Nom du fichier, extension comprise.
    pub file: String,
    pub aumid: Option<String>,
    pub target: Option<String>,
}

/// Raccourcis épinglés, sans ordre. Lecture seule.
pub fn taskbar_links(_com: &Com) -> Vec<Link> {
    let Some(base) = std::env::var_os("APPDATA") else {
        return vec![];
    };
    let dir =
        PathBuf::from(base).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
    files
        .filter_map(|f| {
            let file = f.file_name().into_string().ok()?;
            file.to_lowercase().ends_with(".lnk").then_some(())?;
            let path = HSTRING::from(f.path().as_os_str());
            // SAFETY: COM est actif ; les chaînes rendues nous appartiennent.
            let (aumid, target) = unsafe {
                let item: IShellItem2 = SHCreateItemFromParsingName(&path, None).ok()?;
                let read = |key| take_string(item.GetString(key).ok()?);
                (
                    read(&PKEY_AppUserModel_ID),
                    read(&PKEY_Link_TargetParsingPath),
                )
            };
            Some(Link {
                file,
                aumid,
                target,
            })
        })
        .collect()
}

/// Liste ordonnée tenue par Windows, sous sa forme brute.
pub fn taskbar_order() -> Vec<u8> {
    let mut size = 0u32;
    let read = |out: Option<*mut core::ffi::c_void>, size: &mut u32| {
        // SAFETY: `size` annonce la taille du tampon, ou reçoit celle à prévoir.
        unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                &HSTRING::from(TASKBAND),
                w!("Favorites"),
                RRF_RT_REG_BINARY,
                None,
                out,
                Some(size),
            )
        }
    };
    if read(None, &mut size) != ERROR_SUCCESS || size > 1024 * 1024 {
        return vec![];
    }
    let mut all = vec![0u8; size as usize];
    if read(Some(all.as_mut_ptr().cast()), &mut size) != ERROR_SUCCESS {
        return vec![];
    }
    all.truncate(size as usize);
    all
}

pub fn watch_privacy() {
    watch(CONSENT, Wake::Privacy);
}

pub fn watch_pins() {
    watch(TASKBAND, Wake::Pins);
}

/// Dort jusqu'à un changement, puis prévient le fil principal.
fn watch(path: &'static str, kind: Wake) {
    let run = move || {
        let Some(key) = Key::open(path, true) else {
            return;
        };
        // SAFETY: clé valide ; sans événement, l'appel bloque jusqu'au prochain changement.
        while unsafe {
            RegNotifyChangeKeyValue(key.0, true, REG_NOTIFY_CHANGE_LAST_SET, None, false)
        } == ERROR_SUCCESS
        {
            wake(kind);
        }
    };
    let thread = std::thread::Builder::new().name("témoins".into());
    // Sans ce fil, les changements sont seulement lus au lancement.
    let _ = thread.stack_size(64 * 1024).spawn(run);
}

pub fn starts_with_windows() -> bool {
    let mut size = 0;
    // SAFETY: seule la taille est demandée.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            RUN_NAME,
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        )
    }
    .is_ok()
}

pub fn start_with_windows(on: bool) -> bool {
    std::env::current_exe().is_ok_and(|exe| start_program(&exe, on))
}

/// Même réglage pour le programme `exe`, qui n'est pas forcément celui-ci.
pub fn start_program(exe: &Path, on: bool) -> bool {
    let value: Vec<u16> = format!("\"{}\"", exe.display())
        .encode_utf16()
        .chain([0])
        .collect();
    // SAFETY: chaîne terminée par zéro ; la taille est donnée en octets.
    unsafe {
        if on {
            let bytes = value.len() as u32 * 2;
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                RUN_NAME,
                REG_SZ.0,
                Some(value.as_ptr().cast()),
                bytes,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, RUN_NAME)
        }
    }
    .is_ok()
}

pub fn pictures() -> Option<PathBuf> {
    known(&FOLDERID_Pictures)
}

pub fn downloads() -> Option<PathBuf> {
    known(&FOLDERID_Downloads)
}

fn known(folder: &GUID) -> Option<PathBuf> {
    // SAFETY: la chaîne rendue nous appartient et est libérée après copie.
    unsafe {
        let p = SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, None).ok()?;
        crate::take_string(p).map(PathBuf::from)
    }
}

/// Fenêtre de choix de Windows. Bloque : à appeler sur un fil à part.
pub fn choose(folder: bool) -> Option<PathBuf> {
    // SAFETY: COM est activé pour ce fil dédié ; la chaîne rendue nous appartient.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let d: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        if folder {
            d.SetOptions(d.GetOptions().ok()? | FOS_PICKFOLDERS).ok()?;
        }
        d.Show(None).ok()?;
        let path = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        crate::take_string(path).map(PathBuf::from)
    }
}
