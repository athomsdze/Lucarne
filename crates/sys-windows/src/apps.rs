//! Applications installées, classiques et empaquetées, lues dans le dossier « Applications ».

use crate::take_string;
use core_portable::catalog::{App, MAX_APPS};
use windows::Win32::Storage::EnhancedStorage::PKEY_Link_TargetParsingPath;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItem2, KF_FLAG_DEFAULT,
    SHGetKnownFolderItem, SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
};
use windows::core::{Interface, Result};

/// COM actif sur le fil courant tant que cette valeur existe.
pub struct Com(());

impl Com {
    pub fn new() -> Result<Self> {
        // SAFETY: chaque initialisation réussie est compensée une fois par `Drop`.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok()?;
        Ok(Self(()))
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: compense l'initialisation réussie de `new`.
        unsafe { CoUninitialize() };
    }
}

fn text(item: &IShellItem2, kind: SIGDN) -> Option<String> {
    // SAFETY: l'interface est valide ; la chaîne rendue nous appartient.
    unsafe { take_string(item.GetDisplayName(kind).ok()?) }
}

fn target(item: &IShellItem2) -> Option<String> {
    // SAFETY: l'interface est valide ; la chaîne rendue nous appartient.
    unsafe { take_string(item.GetString(&PKEY_Link_TargetParsingPath).ok()?) }
}

/// Lit la liste actuelle. La référence à `Com` garantit que COM est prêt sur ce fil.
pub fn installed(_com: &Com) -> Result<Vec<App>> {
    // SAFETY: COM est initialisé ; les interfaces sont comptées et libérées par leurs types.
    let items: IEnumShellItems = unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        folder.BindToHandler(None, &BHID_EnumItems)?
    };
    let mut out = Vec::new();
    while out.len() < MAX_APPS {
        let mut slot = [None];
        // SAFETY: le tableau d'une case correspond au nombre d'éléments demandé.
        if unsafe { items.Next(&mut slot, None) }.is_err() {
            break;
        }
        let Some(item) = slot[0].take() else { break };
        let Ok(item) = item.cast::<IShellItem2>() else {
            continue;
        };
        if let (Some(id), Some(name)) = (
            text(&item, SIGDN_PARENTRELATIVEPARSING),
            text(&item, SIGDN_NORMALDISPLAY),
        ) {
            out.push(App {
                id,
                name,
                target: target(&item),
            });
        }
    }
    Ok(out)
}
