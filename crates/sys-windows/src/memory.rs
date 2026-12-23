//! Restitution de mémoire après une grosse fenêtre passagère.

use windows::Win32::System::Memory::{HEAP_INFORMATION_CLASS, HeapSetInformation};

/// Demande à Windows de reprendre les blocs libres qu'il gardait en réserve pour nous.
pub fn give_back() {
    // HEAP_OPTIMIZE_RESOURCES_INFORMATION : version 1, aucun drapeau.
    let request: [u32; 2] = [1, 0];
    const OPTIMIZE_RESOURCES: HEAP_INFORMATION_CLASS = HEAP_INFORMATION_CLASS(3);
    // SAFETY: structure locale de la taille annoncée ; sans tas désigné, tous sont concernés.
    let _ = unsafe {
        HeapSetInformation(
            None,
            OPTIMIZE_RESOURCES,
            Some(request.as_ptr().cast()),
            size_of_val(&request),
        )
    };
}
