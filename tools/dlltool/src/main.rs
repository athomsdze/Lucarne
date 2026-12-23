//! Remplace `dlltool` pendant la compilation : celui livré avec Rust réclame `as.exe`, absent.
//!
//! Ne sait faire que ce que `rustc` demande : une bibliothèque d'importation 64 bits.
//! Écrit le format long de GNU, où chaque bibliothèque porte sa propre étiquette d'en-tête.
//! Le format court partage une étiquette par DLL : l'éditeur de liens GNU laisse alors des
//! fonctions non reliées dès que deux bibliothèques visent la même DLL.
//! N'est jamais livré avec le produit.

use ar_archive_writer::{
    ArchiveKind, DEFAULT_OBJECT_READER, NewArchiveMember, write_archive_to_stream,
};
use std::error::Error;
use std::fs;
use std::io::Cursor;

const ADDR32NB: u16 = 3;
const REL32: u16 = 4;
const DATA: u32 = 0xC000_0040;
const CODE: u32 = 0x6000_0020;
const ALIGN2: u32 = 0x0020_0000;
const ALIGN4: u32 = 0x0030_0000;
const ALIGN8: u32 = 0x0040_0000;

struct Export {
    name: String,
    ordinal: u16,
    noname: bool,
}

struct Section {
    name: &'static [u8; 8],
    flags: u32,
    bytes: Vec<u8>,
    /// Position, symbole visé, type.
    relocs: Vec<(u32, u32, u16)>,
}

/// Section portant le symbole, comptée à partir de 1 ; 0 si le symbole est ailleurs.
struct Symbol {
    name: String,
    section: i16,
    external: bool,
}

fn main() -> Result<(), Box<dyn Error>> {
    let (mut def, mut dll, mut lib) = (None, None, None);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-d" => def = args.next(),
            "-D" => dll = args.next(),
            "-l" => lib = args.next(),
            "-m" => {
                if args.next().as_deref() != Some("i386:x86-64") {
                    return Err("seule l'architecture x86-64 est prise en charge".into());
                }
            }
            "-f" | "--temp-prefix" => drop(args.next()),
            "--no-leading-underscore" => {}
            other => return Err(format!("option inconnue : {other}").into()),
        }
    }
    let def = def.ok_or("option -d absente")?;
    let dll = dll.ok_or("option -D absente")?;
    let lib = lib.ok_or("option -l absente")?;
    let exports = parse(&fs::read_to_string(def)?)?;
    let members = objects(&dll, &exports)
        .into_iter()
        .map(|(name, bytes)| NewArchiveMember::new(bytes, &DEFAULT_OBJECT_READER, name));
    let mut out = Cursor::new(Vec::new());
    write_archive_to_stream(
        &mut out,
        &members.collect::<Vec<_>>(),
        ArchiveKind::Gnu,
        false,
        None,
    )?;
    fs::write(lib, out.into_inner())?;
    Ok(())
}

/// En-tête, une entrée par fonction, puis fin de table. L'éditeur de liens trie par nom de
/// membre : les lettres h, s et t donnent cet ordre.
fn objects(dll: &str, exports: &[Export]) -> Vec<(String, Vec<u8>)> {
    let mut id = 0xcbf2_9ce4_8422_2325_u64;
    let mut feed = |text: &str| {
        for b in text.bytes().chain([0]) {
            id = (id ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    };
    feed(dll);
    exports
        .iter()
        .for_each(|e| feed(&format!("{}@{}", e.name, e.ordinal)));
    let id = format!("d{id:016x}");
    let (head, title) = (format!("_head_{id}"), format!("{id}_iname"));
    let data = |name, align, bytes, relocs| Section {
        name,
        flags: DATA | align,
        bytes,
        relocs,
    };
    let sym = |name: &str, section, external| Symbol {
        name: name.into(),
        section,
        external,
    };

    let mut out = vec![(
        format!("{id}h.o"),
        coff(
            &[
                data(
                    b".idata$2",
                    ALIGN4,
                    vec![0; 20],
                    vec![(0, 0, ADDR32NB), (12, 3, ADDR32NB), (16, 1, ADDR32NB)],
                ),
                data(b".idata$5", ALIGN8, vec![], vec![]),
                data(b".idata$4", ALIGN8, vec![], vec![]),
            ],
            &[
                sym(".idata$4", 3, false),
                sym(".idata$5", 2, false),
                sym(&head, 1, true),
                sym(&title, 0, true),
            ],
        ),
    )];
    for (i, e) in exports.iter().enumerate() {
        let mut sections = vec![
            Section {
                name: b".text\0\0\0",
                flags: CODE | ALIGN4,
                bytes: vec![0xFF, 0x25, 0, 0, 0, 0, 0x90, 0x90],
                relocs: vec![(2, 1, REL32)],
            },
            data(b".idata$7", ALIGN4, vec![0; 4], vec![(0, 2, ADDR32NB)]),
        ];
        let mut symbols = vec![
            sym(&e.name, 1, true),
            sym(&format!("__imp_{}", e.name), 3, true),
            sym(&head, 0, true),
        ];
        let (value, relocs) = if e.noname {
            ((1 << 63) | u64::from(e.ordinal), vec![])
        } else {
            symbols.push(sym(".idata$6", 5, false));
            (0, vec![(0, 3, ADDR32NB)])
        };
        for name in [b".idata$5", b".idata$4"] {
            sections.push(data(
                name,
                ALIGN8,
                value.to_le_bytes().to_vec(),
                relocs.clone(),
            ));
        }
        if !e.noname {
            let mut hint = e.ordinal.to_le_bytes().to_vec();
            hint.extend(e.name.bytes().chain([0]));
            hint.resize(hint.len().next_multiple_of(2), 0);
            sections.push(data(b".idata$6", ALIGN2, hint, vec![]));
        }
        out.push((format!("{id}s{i:05}.o"), coff(&sections, &symbols)));
    }
    let mut name: Vec<u8> = dll.bytes().chain([0]).collect();
    name.resize(name.len().next_multiple_of(4), 0);
    out.push((
        format!("{id}t.o"),
        coff(
            &[
                data(b".idata$4", ALIGN8, vec![0; 8], vec![]),
                data(b".idata$5", ALIGN8, vec![0; 8], vec![]),
                data(b".idata$7", ALIGN4, name, vec![]),
            ],
            &[sym(&title, 3, true)],
        ),
    ));
    out
}

/// Fichier objet COFF x86-64 : en-têtes, contenus, relocalisations, symboles, longs noms.
fn coff(sections: &[Section], symbols: &[Symbol]) -> Vec<u8> {
    let mut headers = Vec::new();
    let mut body = Vec::new();
    let start = 20 + 40 * sections.len();
    for s in sections {
        let at = |len: usize, empty| if empty { 0 } else { (start + len) as u32 };
        let raw = at(body.len(), s.bytes.is_empty());
        body.extend(&s.bytes);
        let relocs = at(body.len(), s.relocs.is_empty());
        for (offset, symbol, kind) in &s.relocs {
            body.extend(offset.to_le_bytes());
            body.extend(symbol.to_le_bytes());
            body.extend(kind.to_le_bytes());
        }
        headers.extend(s.name);
        for v in [0, 0, s.bytes.len() as u32, raw, relocs, 0] {
            headers.extend(v.to_le_bytes());
        }
        headers.extend((s.relocs.len() as u32).to_le_bytes());
        headers.extend(s.flags.to_le_bytes());
    }
    let mut out = Vec::new();
    out.extend(0x8664_u16.to_le_bytes());
    out.extend((sections.len() as u16).to_le_bytes());
    out.extend(0_u32.to_le_bytes());
    out.extend(((start + body.len()) as u32).to_le_bytes());
    out.extend((symbols.len() as u32).to_le_bytes());
    out.extend([0; 4]);
    out.extend(headers);
    out.extend(body);
    let mut strings = Vec::new();
    for s in symbols {
        if s.name.len() <= 8 {
            let mut short = [0; 8];
            short[..s.name.len()].copy_from_slice(s.name.as_bytes());
            out.extend(short);
        } else {
            out.extend(0_u32.to_le_bytes());
            out.extend((4 + strings.len() as u32).to_le_bytes());
            strings.extend(s.name.bytes().chain([0]));
        }
        out.extend(0_u32.to_le_bytes());
        out.extend(s.section.to_le_bytes());
        out.extend(0_u16.to_le_bytes());
        out.extend([if s.external { 2 } else { 3 }, 0]);
    }
    out.extend((4 + strings.len() as u32).to_le_bytes());
    out.extend(strings);
    out
}
/// Lit `nom`, `nom @12` ou `nom @12 NONAME`. Toute autre forme est refusée.
fn parse(def: &str) -> Result<Vec<Export>, String> {
    let mut exports = Vec::new();
    let mut started = false;
    for line in def
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with(';'))
    {
        if !started {
            started = line == "EXPORTS";
            if !started && !line.starts_with("LIBRARY") {
                return Err(format!("ligne inattendue : {line}"));
            }
            continue;
        }
        let mut words = line.split_whitespace();
        let name = words
            .next()
            .unwrap_or_default()
            .trim_matches('"')
            .to_owned();
        let (mut ordinal, mut noname) = (0, false);
        for word in words {
            match word {
                "NONAME" => noname = true,
                _ => {
                    ordinal = word
                        .strip_prefix('@')
                        .and_then(|n| n.parse().ok())
                        .ok_or_else(|| format!("export incompris : {line}"))?;
                }
            }
        }
        exports.push(Export {
            name,
            ordinal,
            noname,
        });
    }
    Ok(exports)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_les_formes_attendues() {
        let e = parse("LIBRARY a.dll\nEXPORTS\n  Sleep\n  \"Autre\" @12 NONAME\n").unwrap();
        assert_eq!(
            (e[0].name.as_str(), e[0].ordinal, e[0].noname),
            ("Sleep", 0, false)
        );
        assert_eq!(
            (e[1].name.as_str(), e[1].ordinal, e[1].noname),
            ("Autre", 12, true)
        );
        assert!(parse("LIBRARY a\nEXPORTS\nx = y\n").is_err());
        assert!(parse("n'importe quoi").is_err());
    }
}
