// Ajoute à un programme son icône, sa fiche d'identité et son manifeste, sans outil extérieur.
// Repris par le `build.rs` de chaque programme.
//
// Le manifeste déclare Windows 10 et 11 : sans lui, Windows refuse la surface du visualiseur.

use core_portable::art::logo;
use std::path::PathBuf;

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
<supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
</application></compatibility>
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
<requestedExecutionLevel level="asInvoker" uiAccess="false"/>
</requestedPrivileges></security></trustInfo>
</assembly>"#;

const RT_ICON: u32 = 3;
const RT_GROUP_ICON: u32 = 14;
const RT_VERSION: u32 = 16;
const RT_MANIFEST: u32 = 24;

fn put16(o: &mut Vec<u8>, v: usize) {
    o.extend((v as u16).to_le_bytes());
}

fn put32(o: &mut Vec<u8>, v: usize) {
    o.extend((v as u32).to_le_bytes());
}

/// Image d'icône au format de Windows : lignes de bas en haut, masque vide.
fn icon(side: usize) -> Vec<u8> {
    let m = logo(side);
    let mut o = Vec::new();
    for v in [40, side, side * 2, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
        put32(&mut o, v);
    }
    for row in m.px.chunks_exact(side).rev() {
        for p in row {
            // L'icône attend des couleurs non multipliées par la transparence.
            let a = p >> 24;
            let ch = |s: u32| ((p >> s & 255) * 255).checked_div(a).unwrap_or(0).min(255) as u8;
            o.extend([ch(0), ch(8), ch(16), a as u8]);
        }
    }
    o.resize(o.len() + side.div_ceil(32) * 4 * side, 0);
    o
}

fn directory(o: &mut Vec<u8>, entries: &[(u32, usize)]) {
    put32(o, 0);
    put32(o, 0);
    put32(o, 0);
    put16(o, 0);
    put16(o, entries.len());
    for (id, at) in entries {
        put32(o, *id as usize);
        put32(o, *at);
    }
}

/// Un élément de la fiche d'identité : nom, valeur, puis éléments contenus.
fn entry(name: &str, value: &[u8], length: usize, text: bool, inside: &[Vec<u8>]) -> Vec<u8> {
    let mut o = Vec::new();
    for v in [0, length, usize::from(text)] {
        put16(&mut o, v);
    }
    for c in name.encode_utf16().chain([0]) {
        put16(&mut o, c.into());
    }
    for part in std::iter::once(value).chain(inside.iter().map(Vec::as_slice)) {
        o.resize(o.len().next_multiple_of(4), 0);
        o.extend(part);
    }
    let all = o.len() as u16;
    o[..2].copy_from_slice(&all.to_le_bytes());
    o
}

/// Ce que montrent les propriétés du fichier et le gestionnaire des tâches.
fn identity(description: &str) -> Vec<u8> {
    let version = std::env::var("CARGO_PKG_VERSION").expect("fourni par cargo");
    let mut n = version.split('.').map(|v| v.parse::<usize>().unwrap_or(0));
    let mut next = || n.next().unwrap_or(0);
    let (high, low) = (next() << 16 | next(), next() << 16);
    let mut fixed = Vec::new();
    for v in [0xFEEF_04BD, 0x1_0000, high, low, high, low, 0x3F, 0, 0x4_0004, 1, 0, 0, 0] {
        put32(&mut fixed, v);
    }
    let lines = [
        ("FileDescription", description),
        ("FileVersion", &version),
        ("ProductName", "Lucarne"),
        ("ProductVersion", &version),
    ]
    .map(|(name, text)| {
        let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let bytes: Vec<u8> = wide.iter().flat_map(|c| c.to_le_bytes()).collect();
        entry(name, &bytes, wide.len(), true, &[])
    });
    let table = entry("040C04B0", &[], 0, true, &lines);
    let strings = entry("StringFileInfo", &[], 0, true, &[table]);
    let language = entry("Translation", &[0x0C, 0x04, 0xB0, 0x04], 4, false, &[]);
    let languages = entry("VarFileInfo", &[], 0, true, &[language]);
    entry("VS_VERSION_INFO", &fixed, fixed.len(), false, &[strings, languages])
}

fn embed(description: &str) {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../app/resource.rs");
    let sides = [16usize, 32, 48, 128];
    let icons = sides.map(icon);
    let mut group = Vec::new();
    [0, 1, sides.len()]
        .iter()
        .for_each(|v| put16(&mut group, *v));
    for (i, side) in sides.iter().enumerate() {
        group.extend([*side as u8, *side as u8, 0, 0]);
        put16(&mut group, 1);
        put16(&mut group, 32);
        put32(&mut group, icons[i].len());
        put16(&mut group, i + 1);
    }
    // Type, numéro, contenu ; triés par type puis par numéro.
    let mut all: Vec<(u32, u32, &[u8])> = Vec::new();
    for (i, data) in icons.iter().enumerate() {
        all.push((RT_ICON, i as u32 + 1, data));
    }
    all.push((RT_GROUP_ICON, 1, &group));
    let identity = identity(description);
    all.push((RT_VERSION, 1, &identity));
    all.push((RT_MANIFEST, 1, MANIFEST.as_bytes()));

    const HIGH: usize = 0x8000_0000;
    let kinds = [RT_ICON, RT_GROUP_ICON, RT_VERSION, RT_MANIFEST];
    let size = |n: usize| 16 + 8 * n;
    let count = |k: u32| all.iter().filter(|r| r.0 == k).count();
    let ids_at = size(kinds.len());
    let langs_at = ids_at + kinds.iter().map(|k| size(count(*k))).sum::<usize>();
    let leaves_at = langs_at + size(1) * all.len();
    let data_at = leaves_at + 16 * all.len();

    let mut o = Vec::new();
    let mut at = ids_at;
    let roots: Vec<(u32, usize)> = kinds
        .iter()
        .map(|k| {
            let here = at;
            at += size(count(*k));
            (*k, here | HIGH)
        })
        .collect();
    directory(&mut o, &roots);
    let mut n = 0;
    for k in kinds {
        let ids: Vec<(u32, usize)> = all
            .iter()
            .filter(|r| r.0 == k)
            .map(|r| {
                n += 1;
                (r.1, (langs_at + size(1) * (n - 1)) | HIGH)
            })
            .collect();
        directory(&mut o, &ids);
    }
    for i in 0..all.len() {
        directory(&mut o, &[(1033, leaves_at + 16 * i)]);
    }
    let (mut data, mut fixes) = (Vec::new(), Vec::new());
    for r in &all {
        fixes.push(o.len());
        put32(&mut o, data_at + data.len());
        put32(&mut o, r.2.len());
        put32(&mut o, 0);
        put32(&mut o, 0);
        data.extend_from_slice(r.2);
        data.resize(data.len().next_multiple_of(8), 0);
    }
    o.extend(data);

    // Fichier objet COFF : une section, un symbole, une correction d'adresse par ressource.
    let mut file = Vec::new();
    let relocations = 60 + o.len();
    let symbols = relocations + 10 * fixes.len();
    put16(&mut file, 0x8664);
    put16(&mut file, 1);
    put32(&mut file, 0);
    put32(&mut file, symbols);
    put32(&mut file, 1);
    put32(&mut file, 0);
    file.extend(b".rsrc\0\0\0");
    for v in [0, 0, o.len(), 60, relocations, 0] {
        put32(&mut file, v);
    }
    put16(&mut file, fixes.len());
    put16(&mut file, 0);
    put32(&mut file, 0x4030_0040);
    file.extend(o);
    for f in fixes {
        put32(&mut file, f);
        put32(&mut file, 0);
        put16(&mut file, 3);
    }
    file.extend(b".rsrc\0\0\0");
    put32(&mut file, 0);
    put16(&mut file, 1);
    put16(&mut file, 0);
    file.extend([3, 0]);
    put32(&mut file, 4);

    let out =
        PathBuf::from(std::env::var_os("OUT_DIR").expect("fourni par cargo")).join("lucarne.o");
    std::fs::write(&out, file).expect("écriture de la ressource");
    println!("cargo:rustc-link-arg-bins={}", out.display());
}
