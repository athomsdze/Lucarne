//! Processus et console.

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows::Win32::System::Threading::{
    INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
};
use windows::core::Result;

/// Processus surveillé. La poignée empêche Windows de réattribuer son numéro.
pub struct Watched(HANDLE);

impl Watched {
    pub fn open(pid: u32) -> Result<Self> {
        // SAFETY: appel sans pointeur ; la poignée reçue est fermée par `Drop`.
        unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }.map(Self)
    }

    /// Bloque jusqu'à la fin du processus. `false` si l'attente a échoué.
    pub fn wait(&self) -> bool {
        self.wait_for(INFINITE)
    }

    /// Même attente, limitée à `ms` millisecondes. `false` si le processus vit encore.
    pub fn wait_for(&self, ms: u32) -> bool {
        // SAFETY: la poignée est valide tant que `self` existe.
        unsafe { WaitForSingleObject(self.0, ms) == WAIT_OBJECT_0 }
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        // SAFETY: poignée ouverte par `open`, fermée une seule fois.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Affiche les messages dans la console qui a lancé le programme, s'il y en a une.
pub fn attach_console() {
    // SAFETY: aucun pointeur ; échoue sans effet s'il n'y a pas de console.
    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}
