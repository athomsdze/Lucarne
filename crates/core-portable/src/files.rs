//! Écriture atomique : l'ancien fichier reste intact tant que le nouveau n'est pas sur disque.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;

pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut name = path
        .file_name()
        .ok_or(io::ErrorKind::InvalidInput)?
        .to_owned();
    name.push(format!(".{}.tmp", std::process::id()));
    let temp = path.with_file_name(name);
    let result = File::create(&temp)
        .and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all()))
        .and_then(|()| fs::rename(&temp, path));
    if result.is_err() {
        // L'erreur d'origine est plus utile que celle du ménage.
        let _ = fs::remove_file(&temp);
    }
    result
}

/// Lit un fichier entier en refusant ceux qui dépassent `max` octets.
pub fn read_limited(path: &Path, max: u64) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    File::open(path)?.take(max + 1).read_to_end(&mut out)?;
    if out.len() as u64 > max {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("core-portable-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remplace_sans_laisser_de_reste() {
        let dir = temp_dir("atomic");
        let path = dir.join("sous/config.toml");
        write_atomic(&path, b"un").unwrap();
        write_atomic(&path, b"deux").unwrap();
        assert_eq!(read_limited(&path, 4).unwrap(), b"deux");
        assert!(read_limited(&path, 3).is_err());
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }
}
