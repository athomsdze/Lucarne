//! Mise à jour automatique : un installateur signé, publié sur GitHub ou déposé sur ce PC.
//!
//! Un fichier sans la bonne signature, ou d'une version déjà dépassée,
//! est ignoré.

use crate::data_dir;
use crate::web::{Host, get, get_limited};
use core_portable::DATA_DIR;
use core_portable::files::read_limited;
use core_portable::update::{Notice, from_hex, newer};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;
use windows::Win32::Security::Cryptography::{
    BCRYPT_ECCKEY_BLOB, BCRYPT_ECCPUBLIC_BLOB, BCRYPT_ECDSA_P256_ALG_HANDLE,
    BCRYPT_ECDSA_PUBLIC_P256_MAGIC, BCRYPT_FLAGS, BCRYPT_KEY_HANDLE, BCRYPT_SHA256_ALG_HANDLE,
    BCryptDestroyKey, BCryptHash, BCryptImportKeyPair, BCryptVerifySignature,
};

/// Clé publique, seule capable de reconnaître nos versions. La clé privée n'est pas ici.
const KEY: &str = include_str!("update.pub");
const SETUP: &str = "Lucarne-Setup.exe";
const NOTICE: &str = "mise-a-jour.json";
/// Dernière version essayée : un échec ne doit pas recommencer sans fin.
const TRIED: &str = "essai";
const MAX_SETUP: u64 = 64 << 20;
/// Dépôt GitHub où les versions sont publiées.
const REPO: &str = "athomsdze/Lucarne";

pub struct Ready {
    pub version: String,
    setup: PathBuf,
}

/// Dossier où une nouvelle version est déposée.
fn inbox() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("USERPROFILE")?);
    home.is_absolute()
        .then(|| home.join("Lucarne").join("Mises à jour"))
}

fn work() -> Option<PathBuf> {
    Some(data_dir()?.join("maj"))
}

/// Seule la version installée se met à jour : la version portable reste comme elle est.
pub fn installed() -> bool {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let exe = std::env::current_exe();
    matches!((base, exe), (Some(b), Ok(e)) if e.starts_with(b.join("Programs").join(DATA_DIR)))
}

/// Date de la dernière annonce déposée.
pub fn stamp() -> Option<SystemTime> {
    fs::metadata(inbox()?.join(NOTICE)).ok()?.modified().ok()
}

/// Télécharge la dernière version publiée, seulement si elle est plus récente et bien signée.
/// Lent : hors du fil d'affichage.
pub fn download(current: &str) -> Option<Ready> {
    let notice = get(
        Host::Updates,
        &format!("/{REPO}/releases/latest/download/{NOTICE}"),
    )?;
    accept(&notice, &work()?, current, KEY, |version| {
        let path = format!("/{REPO}/releases/download/v{version}/{SETUP}");
        get_limited(Host::Updates, &path, MAX_SETUP as usize)
    })
}

/// Contrôle la version déposée et la copie à l'abri. Lent : hors du fil d'affichage.
pub fn prepare(current: &str) -> Option<Ready> {
    prepare_from(&inbox()?, &work()?, current, KEY)
}

fn prepare_from(from: &Path, to: &Path, current: &str, key: &str) -> Option<Ready> {
    let notice = read_limited(&from.join(NOTICE), 4096).ok()?;
    accept(&notice, to, current, key, |_| {
        read_limited(&from.join(SETUP), MAX_SETUP).ok()
    })
}

/// `setup` n'est demandé qu'une fois l'annonce reconnue.
fn accept(
    notice: &[u8],
    to: &Path,
    current: &str,
    key: &str,
    setup: impl FnOnce(&str) -> Option<Vec<u8>>,
) -> Option<Ready> {
    let notice = Notice::parse(notice)?;
    let tried = fs::read_to_string(to.join(TRIED)).unwrap_or_default();
    if !newer(&notice.version, current) || tried == notice.version {
        return None;
    }
    if !verify(
        &from_hex(key)?,
        &sha256(notice.signed().as_bytes())?,
        &from_hex(&notice.signature)?,
    ) {
        return None;
    }
    // Contrôlé en mémoire puis écrit par nous : le fichier ne peut plus changer entre-temps.
    let bytes = setup(&notice.version)?;
    if sha256(&bytes)? != from_hex(&notice.sha256)? {
        return None;
    }
    fs::create_dir_all(to).ok()?;
    let setup = to.join(SETUP);
    fs::write(&setup, bytes).ok()?;
    Some(Ready {
        version: notice.version,
        setup,
    })
}

/// Lance l'installateur, qui ferme Lucarne, le remplace et le rouvre.
pub fn apply(r: &Ready) -> bool {
    let Some(folder) = r.setup.parent() else {
        return false;
    };
    fs::write(folder.join(TRIED), &r.version).is_ok()
        && Command::new(&r.setup)
            .arg("--quiet")
            .current_dir(folder)
            .spawn()
            .is_ok()
}

/// Rend `true` une fois, au premier lancement qui suit une mise à jour réussie.
pub fn just_updated(current: &str) -> bool {
    let Some(dir) = work() else { return false };
    let done = fs::read_to_string(dir.join(TRIED)).is_ok_and(|v| v == current);
    if done {
        let _ = fs::remove_file(dir.join(TRIED));
        // L'installateur peut finir juste après nous : il sera remplacé la prochaine fois.
        let _ = fs::remove_file(dir.join(SETUP));
    }
    done
}

pub(crate) fn sha256(bytes: &[u8]) -> Option<[u8; 32]> {
    let mut out = [0; 32];
    // SAFETY: algorithme fourni par Windows ; les tampons vivent pendant l'appel.
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, bytes, &mut out) }
        .is_ok()
        .then_some(out)
}

fn verify(key: &[u8; 64], hash: &[u8; 32], signature: &[u8; 64]) -> bool {
    let head = BCRYPT_ECCKEY_BLOB {
        dwMagic: BCRYPT_ECDSA_PUBLIC_P256_MAGIC,
        cbKey: 32,
    };
    let mut blob = Vec::with_capacity(72);
    blob.extend(head.dwMagic.to_le_bytes());
    blob.extend(head.cbKey.to_le_bytes());
    blob.extend(key);
    let mut handle = BCRYPT_KEY_HANDLE::default();
    // SAFETY: clé au format annoncé ; la poignée reçue est rendue une seule fois.
    unsafe {
        let alg = BCRYPT_ECDSA_P256_ALG_HANDLE;
        if BCryptImportKeyPair(alg, None, BCRYPT_ECCPUBLIC_BLOB, &mut handle, &blob, 0).is_err() {
            return false;
        }
        let ok = BCryptVerifySignature(handle, None, hash, signature, BCRYPT_FLAGS(0)).is_ok();
        let _ = BCryptDestroyKey(handle);
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Clé jetable, fabriquée pour cet essai.
    const TEST_KEY: &str = concat!(
        "a2719bbe3f5f73330b480c9b3165228bd5ce96661f5dbae2126e3351a677ca72",
        "2c2f065cd10e997c2057963fab702dd7492a0e2fee537426b471d4e3148fa1c2"
    );
    const HASH: &str = "71b4e190fc7a0aa86f24cb18d88c09bfd8a45292f1ae434fac3c0351f4d838d3";
    const SIGNATURE: &str = concat!(
        "023b4b6588fff169dac35afcf35b4777675bda1ba51a4e37251f766dda7144a3",
        "a9fb24626111657150d8680cfb7aaacaba5acf99fe2b4bf88c96bbe2041300b6"
    );

    #[test]
    fn seule_une_version_signee_et_plus_recente_passe() {
        let dir = std::env::temp_dir().join(format!("lucarne-maj-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (from, to) = (dir.join("depot"), dir.join("maj"));
        fs::create_dir_all(&from).unwrap();
        let put = |version: &str, bytes: &str| {
            fs::write(from.join(SETUP), bytes).unwrap();
            let text =
                format!(r#"{{"version":"{version}","sha256":"{HASH}","signature":"{SIGNATURE}"}}"#);
            fs::write(from.join(NOTICE), text).unwrap();
        };
        let check = |current: &str, key: &str| prepare_from(&from, &to, current, key);
        assert!(check("1.0.0", TEST_KEY).is_none(), "rien de déposé");
        put("1.2.0", "essai");
        assert!(check("1.2.0", TEST_KEY).is_none(), "déjà installée");
        assert!(
            check("1.0.0", KEY).is_none(),
            "signée par quelqu'un d'autre"
        );
        let ready = check("1.0.0", TEST_KEY).unwrap();
        assert_eq!(fs::read(&ready.setup).unwrap(), b"essai");
        put("1.3.0", "essai");
        assert!(check("1.0.0", TEST_KEY).is_none(), "numéro maquillé");
        put("1.2.0", "autre");
        assert!(check("1.0.0", TEST_KEY).is_none(), "fichier changé");
        let forged = fs::read(from.join(NOTICE)).unwrap();
        let asked = accept(&forged, &to, "1.0.0", KEY, |_| {
            panic!("téléchargé sans signature")
        });
        assert!(asked.is_none());
        put("1.2.0", "essai");
        fs::write(to.join(TRIED), "1.2.0").unwrap();
        assert!(check("1.0.0", TEST_KEY).is_none(), "déjà essayée");
        fs::remove_dir_all(dir).unwrap();
    }
}
