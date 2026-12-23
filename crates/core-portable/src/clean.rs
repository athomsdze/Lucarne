//! Nettoyage : seulement des caches et des fichiers temporaires connus, jamais un dossier personnel.
//!
//! Règles : aucun lien n'est suivi, aucun fichier utilisé n'est touché, le cache d'une application
//! ouverte est laissé tel quel, et un fichier temporaire de moins d'un jour est gardé.

use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

pub const GROUPS: [(&str, &str); 6] = [
    ("Temporaires", "Inutilisés depuis un jour"),
    ("Shaders", "Les jeux les recréent au lancement"),
    ("Navigateurs", "Cache seul, pas les mots de passe"),
    ("Applis", "Discord, Spotify, Steam, Roblox"),
    ("Rapports", "Erreurs passées, miniatures"),
    ("Corbeille", "Vidée pour de bon"),
];
pub const COUNT: usize = GROUPS.len();
/// Rang de la corbeille, vidée par Windows et non fichier par fichier.
pub const BIN: usize = 5;

const DAY: Duration = Duration::from_secs(24 * 3600);
const MAX_DEPTH: usize = 40;

/// Dossiers de base, donnés par Windows.
#[derive(Debug, Clone, Default)]
pub struct Roots {
    pub temp: PathBuf,
    pub local: PathBuf,
    pub low: PathBuf,
    pub roaming: PathBuf,
    pub steam: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rule {
    /// Tout le contenu est un cache.
    Cache,
    /// Chaque élément n'est retiré que si rien n'y a bougé depuis un jour.
    Old,
    /// Seulement les fichiers dont le nom commence ainsi.
    Prefix(&'static str),
}

/// Nom affiché et programme d'une application à fermer avant de vider son cache.
type Owner = (&'static str, &'static str);

#[derive(Debug, Clone)]
pub struct Spot {
    pub path: PathBuf,
    pub group: usize,
    rule: Rule,
    owner: Option<Owner>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Report {
    pub bytes: u64,
    pub files: u64,
    /// Éléments laissés, car utilisés ou refusés par Windows.
    pub kept: u64,
}

const CHROMIUM: [(&str, Owner); 5] = [
    (
        r"BraveSoftware\Brave-Browser\User Data",
        ("Brave", "brave.exe"),
    ),
    (r"Google\Chrome\User Data", ("Chrome", "chrome.exe")),
    (r"Microsoft\Edge\User Data", ("Edge", "msedge.exe")),
    (r"Vivaldi\User Data", ("Vivaldi", "vivaldi.exe")),
    (r"Chromium\User Data", ("Chromium", "chromium.exe")),
];
/// Caches d'un profil de navigateur. Ni cookies, ni mots de passe, ni historique, ni sites hors ligne.
const WEB: [&str; 6] = [
    "Cache",
    "Code Cache",
    "GPUCache",
    "DawnCache",
    "DawnGraphiteCache",
    "DawnWebGPUCache",
];
const DISCORD: Owner = ("Discord", "discord.exe");
const STEAM: Owner = ("Steam", "steam.exe");
const FIREFOX: Owner = ("Firefox", "firefox.exe");

/// Un vrai dossier, et non un lien vers un autre endroit.
fn real_dir(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !linked(&m))
}

#[cfg(windows)]
fn linked(m: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const REPARSE_POINT: u32 = 0x400;
    m.file_attributes() & REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn linked(m: &Metadata) -> bool {
    m.file_type().is_symlink()
}

/// Le fichier n'est ouvert par aucun programme.
#[cfg(windows)]
fn unused(p: &Path, m: &Metadata) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    // Demander aussi l'écriture révèle un programme en cours d'exécution.
    fs::OpenOptions::new()
        .read(true)
        .write(!m.permissions().readonly())
        .share_mode(0)
        .open(p)
        .is_ok()
}

#[cfg(not(windows))]
fn unused(_: &Path, _: &Metadata) -> bool {
    true
}

/// Bibliothèques de Steam citées dans `libraryfolders.vdf`.
pub fn steam_libraries(text: &str) -> Vec<PathBuf> {
    text.lines()
        .filter_map(|l| {
            let mut parts = l.split('"').skip(1).step_by(2);
            (parts.next()? == "path").then_some(())?;
            let p = PathBuf::from(parts.next()?.replace(r"\\", r"\"));
            p.is_absolute().then_some(p)
        })
        .collect()
}

/// Endroits présents sur ce PC.
pub fn spots(r: &Roots) -> Vec<Spot> {
    let mut all: Vec<Spot> = Vec::new();
    let mut add = |base: &Path, inside: &str, group, rule, owner| {
        if !base.is_absolute() || !real_dir(base) {
            return;
        }
        // Chaque étage doit être un vrai dossier : un lien pourrait mener ailleurs.
        let mut path = base.to_path_buf();
        for part in inside.split('\\').filter(|p| !p.is_empty()) {
            path.push(part);
            if !real_dir(&path) {
                return;
            }
        }
        if all.iter().all(|s| s.path != path) {
            all.push(Spot {
                path,
                group,
                rule,
                owner,
            });
        }
    };
    add(&r.temp, "", 0, Rule::Old, None);
    add(&r.local, "Temp", 0, Rule::Old, None);

    for p in [
        "D3DSCache",
        r"NVIDIA\DXCache",
        r"NVIDIA\GLCache",
        r"NVIDIA\OptixCache",
        r"NVIDIA Corporation\NV_Cache",
        r"AMD\DxCache",
        r"AMD\DxcCache",
        r"AMD\DX9Cache",
        r"AMD\OglCache",
        r"AMD\VkCache",
        r"AMD\cl.cache",
        r"Intel\ShaderCache",
    ] {
        add(&r.local, p, 1, Rule::Cache, None);
    }
    for p in [
        r"NVIDIA\PerDriverVersion\DXCache",
        r"NVIDIA\PerDriverVersion\GLCache",
        r"Intel\ShaderCache",
        r"AMD\DxCache",
    ] {
        add(&r.low, p, 1, Rule::Cache, None);
    }
    if let Some(steam) = &r.steam {
        let list = steam.join(r"steamapps\libraryfolders.vdf");
        let text = crate::files::read_limited(&list, 1024 * 1024).unwrap_or_default();
        let mut libraries = steam_libraries(&String::from_utf8_lossy(&text));
        libraries.push(steam.clone());
        for l in libraries {
            add(&l, r"steamapps\shadercache", 1, Rule::Cache, Some(STEAM));
        }
    }

    for (base, owner) in CHROMIUM {
        let base = r.local.join(base);
        for name in folders(&base) {
            if name == "Default" || name.starts_with("Profile ") || name == "Guest Profile" {
                for c in WEB {
                    let inside = format!(r"{name}\{c}");
                    add(&base, &inside, 2, Rule::Cache, Some(owner));
                }
            }
        }
        for c in ["ShaderCache", "GrShaderCache", "GraphiteDawnCache"] {
            add(&base, c, 2, Rule::Cache, Some(owner));
        }
    }
    let fox = r.local.join(r"Mozilla\Firefox\Profiles");
    for name in folders(&fox) {
        for c in ["cache2", "startupCache", "shader-cache"] {
            let inside = format!(r"{name}\{c}");
            add(&fox, &inside, 2, Rule::Cache, Some(FIREFOX));
        }
    }

    let discord = r.roaming.join("discord");
    for c in WEB.iter().chain(&["ShaderCache", "GrShaderCache", "logs"]) {
        add(&discord, c, 3, Rule::Cache, Some(DISCORD));
    }
    let spotify = Some(("Spotify", "spotify.exe"));
    add(&r.local, r"Spotify\Data", 3, Rule::Cache, spotify);
    add(&r.local, r"Spotify\Browser\Cache", 3, Rule::Cache, spotify);
    for c in WEB {
        let inside = format!(r"Steam\htmlcache\Default\{c}");
        add(&r.local, &inside, 3, Rule::Cache, Some(STEAM));
        let inside = format!(r"Steam\htmlcache\{c}");
        add(&r.local, &inside, 3, Rule::Cache, Some(STEAM));
    }
    let roblox = Some(("Roblox", "robloxplayerbeta.exe"));
    add(&r.local, r"Roblox\logs", 3, Rule::Cache, roblox);

    add(&r.local, "CrashDumps", 4, Rule::Cache, None);
    for p in ["ReportArchive", "ReportQueue", "Temp"] {
        let inside = format!(r"Microsoft\Windows\WER\{p}");
        add(&r.local, &inside, 4, Rule::Cache, None);
    }
    add(
        &r.local,
        r"Microsoft\Windows\INetCache\IE",
        4,
        Rule::Cache,
        None,
    );
    let explorer = r"Microsoft\Windows\Explorer";
    add(&r.local, explorer, 4, Rule::Prefix("thumbcache_"), None);
    all
}

fn folders(p: &Path) -> Vec<String> {
    fs::read_dir(p)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| f.file_name().into_string().ok())
        .collect()
}

impl Spot {
    /// Application à fermer d'abord. `running` : noms de programmes en minuscules.
    pub fn blocked(&self, running: &[String]) -> Option<&'static str> {
        let (name, program) = self.owner?;
        running.iter().any(|r| r == program).then_some(name)
    }

    /// Ce qui partirait, sans rien toucher.
    pub fn measure(&self, now: SystemTime) -> Report {
        let mut out = Report::default();
        for (path, m) in self.entries() {
            let t = tree(&path, &m);
            if self.wanted(&t, now) {
                out.bytes += t.bytes;
                out.files += t.files.len() as u64;
            }
        }
        out
    }

    pub fn sweep(&self, now: SystemTime) -> Report {
        let mut out = Report::default();
        for (path, m) in self.entries() {
            let t = tree(&path, &m);
            if !self.wanted(&t, now) {
                continue;
            }
            // Un dossier temporaire part en entier ou pas du tout : un programme peut y vivre.
            if self.rule == Rule::Old && !t.files.iter().all(|(p, m)| unused(p, m)) {
                out.kept += 1;
                continue;
            }
            for (p, m) in &t.files {
                if unused(p, m) && fs::remove_file(p).is_ok() {
                    out.bytes += m.len();
                    out.files += 1;
                } else {
                    out.kept += 1;
                }
            }
            for d in t.folders.iter().rev() {
                // Refusé par Windows s'il reste quelque chose dedans : c'est voulu.
                let _ = fs::remove_dir(d);
            }
        }
        out
    }

    fn entries(&self) -> Vec<(PathBuf, Metadata)> {
        if !real_dir(&self.path) {
            return vec![];
        }
        fs::read_dir(&self.path)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|f| {
                let m = f.metadata().ok().filter(|m| !linked(m))?;
                let ok = match self.rule {
                    Rule::Prefix(start) => {
                        m.is_file() && f.file_name().to_string_lossy().starts_with(start)
                    }
                    _ => true,
                };
                ok.then(|| (f.path(), m))
            })
            .collect()
    }

    fn wanted(&self, t: &Tree, now: SystemTime) -> bool {
        // Une date future compte comme récente.
        self.rule != Rule::Old
            || !t.linked && now.duration_since(t.newest).is_ok_and(|age| age > DAY)
    }
}

struct Tree {
    bytes: u64,
    files: Vec<(PathBuf, Metadata)>,
    /// Du plus haut au plus profond.
    folders: Vec<PathBuf>,
    newest: SystemTime,
    /// Contient un lien ou un endroit illisible.
    linked: bool,
}

fn tree(path: &Path, m: &Metadata) -> Tree {
    let mut t = Tree {
        bytes: 0,
        files: vec![],
        folders: vec![],
        newest: SystemTime::UNIX_EPOCH,
        linked: false,
    };
    let mut todo = vec![(path.to_path_buf(), m.clone(), 0)];
    while let Some((p, m, depth)) = todo.pop() {
        // Sans date lisible, l'élément est jugé récent.
        let date = |d: std::io::Result<SystemTime>| d.unwrap_or_else(|_| SystemTime::now());
        t.newest = t.newest.max(date(m.modified())).max(date(m.created()));
        if linked(&m) || depth > MAX_DEPTH {
            t.linked = true;
        } else if m.is_dir() {
            match fs::read_dir(&p) {
                Ok(inside) => {
                    for f in inside.flatten() {
                        match f.metadata() {
                            Ok(m) => todo.push((f.path(), m, depth + 1)),
                            Err(_) => t.linked = true,
                        }
                    }
                }
                Err(_) => t.linked = true,
            }
            t.folders.push(p);
        } else {
            t.bytes += m.len();
            t.files.push((p, m));
        }
    }
    t
}

impl Report {
    pub fn add(&mut self, o: Self) {
        self.bytes += o.bytes;
        self.files += o.files;
        self.kept += o.kept;
    }
}

/// « 3,4 Go », « 215 Mo », « 12 Ko ».
pub fn size_text(v: u64) -> String {
    const KO: f64 = 1024.0;
    let v = v as f64;
    match v {
        _ if v >= KO * KO * KO => format!("{:.1} Go", v / KO / KO / KO).replace('.', ","),
        _ if v >= KO * KO => format!("{:.0} Mo", v / KO / KO),
        _ if v >= 1.0 => format!("{:.0} Ko", (v / KO).ceil()),
        _ => "0 Mo".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(p: PathBuf) -> PathBuf {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, [7u8; 1000]).unwrap();
        p
    }

    #[test]
    fn ne_touche_que_les_caches() {
        let base = std::env::temp_dir().join(format!("lucarne-clean-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let r = Roots {
            temp: base.join("tmp"),
            local: base.join("local"),
            low: base.join("low"),
            roaming: base.join("roaming"),
            steam: Some(base.join("steam")),
        };
        let brave = r.local.join(r"BraveSoftware\Brave-Browser\User Data");
        let gone = [
            put(r.temp.join("vieux.tmp")),
            put(r.temp.join(r"dossier\sous\a.bin")),
            put(r.local.join(r"D3DSCache\x\1.bin")),
            put(r.local.join(r"AMD\DxCache\2.bin")),
            put(brave.join(r"Default\Cache\Cache_Data\f_1")),
            put(brave.join(r"Profile 1\Code Cache\js\f_2")),
            put(r.roaming.join(r"discord\Cache\f_3")),
            put(r.local.join(r"Microsoft\Windows\Explorer\thumbcache_96.db")),
            put(base.join(r"steam\steamapps\shadercache\440\s.bin")),
        ];
        let safe = [
            put(brave.join(r"Default\Login Data")),
            put(brave.join(r"Default\Network\Cookies")),
            put(brave.join(r"Default\History")),
            put(r.roaming.join(r"discord\Local Storage\l.db")),
            put(r.local.join(r"Microsoft\Windows\Explorer\iconcache_16.db")),
            put(r.local.join(r"AMD\CN\gmdb.blb")),
            put(base.join(r"steam\steamapps\common\jeu\jeu.exe")),
            put(base.join(r"documents\cv.docx")),
        ];
        let all = spots(&r);
        assert!(all.iter().all(|s| s.path.starts_with(&base)));
        // Tout vient d'être créé : aucun fichier temporaire ne doit partir aujourd'hui.
        let now = SystemTime::now();
        let temp: Vec<_> = all.iter().filter(|s| s.group == 0).collect();
        assert_eq!(temp.len(), 1);
        assert_eq!(temp[0].measure(now).files, 0);
        assert_eq!(temp[0].sweep(now).files, 0);

        let later = now + DAY * 2;
        let running = vec!["brave.exe".to_string()];
        let blocked = all.iter().filter(|s| s.blocked(&running).is_some());
        assert!(blocked.count() >= 2);
        let mut planned = Report::default();
        all.iter().for_each(|s| planned.add(s.measure(later)));
        assert!(gone.iter().all(|p| p.exists()), "mesurer ne retire rien");
        let mut done = Report::default();
        all.iter().for_each(|s| done.add(s.sweep(later)));
        assert_eq!((done.bytes, done.files), (planned.bytes, planned.files));
        assert_eq!(done.files, gone.len() as u64);
        assert!(gone.iter().all(|p| !p.exists()));
        assert!(safe.iter().all(|p| p.exists()));
        // Les dossiers de départ restent en place.
        assert!(all.iter().all(|s| s.path.exists()));
        fs::remove_dir_all(&base).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn fichier_ouvert_et_lien_laisses() {
        let base = std::env::temp_dir().join(format!("lucarne-lien-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let precious = put(base.join(r"ailleurs\photo.jpg"));
        let open = put(base.join(r"tmp\app\verrou.dat"));
        let beside = put(base.join(r"tmp\app\autre.dat"));
        let link = base.join(r"tmp\raccourci");
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(base.join("ailleurs"))
            .output();
        assert!(made.is_ok_and(|o| o.status.success()));
        let r = Roots {
            temp: base.join("tmp"),
            // Un cache qui est lui-même un lien est refusé.
            local: link.clone(),
            ..Roots::default()
        };
        let handle = fs::File::open(&open).unwrap();
        let all = spots(&r);
        assert_eq!(all.len(), 1);
        let later = SystemTime::now() + DAY * 2;
        let out = all[0].sweep(later);
        assert_eq!((out.files, out.kept), (0, 1));
        assert!(open.exists() && beside.exists() && precious.exists());
        drop(handle);
        assert_eq!(all[0].sweep(later).files, 2);
        assert!(!open.exists() && precious.exists() && link.exists());
        fs::remove_dir(&link).unwrap();
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn bibliotheques_et_tailles() {
        let text = "\"libraryfolders\"\n{\n \"0\"\n {\n  \"path\"\t\t\"D:\\\\Jeux\\\\Steam\"\n  \"label\" \"path\"\n }\n}";
        if cfg!(windows) {
            assert_eq!(steam_libraries(text), [PathBuf::from(r"D:\Jeux\Steam")]);
        }
        assert!(steam_libraries("\"path\" \"relatif\"\n\"path\"").is_empty());
        assert_eq!(size_text(0), "0 Mo");
        assert_eq!(size_text(2_000), "2 Ko");
        assert_eq!(size_text(300 * 1024 * 1024), "300 Mo");
        assert_eq!(size_text(3_650_722_202), "3,4 Go");
    }
}
