include!("../app/resource.rs");

/// Les programmes à installer sont glissés dans celui-ci. `tools/setup.ps1` donne leur dossier ;
/// sans lui, l'installateur se fabrique quand même mais refuse d'installer.
fn main() {
    embed("Installation de Lucarne");
    println!("cargo:rerun-if-env-changed=LUCARNE_PROGRAMS");
    let from = std::env::var_os("LUCARNE_PROGRAMS").map(PathBuf::from);
    let to = PathBuf::from(std::env::var_os("OUT_DIR").expect("fourni par cargo"));
    for name in ["lucarne.exe", "guardian.exe"] {
        let bytes = from.as_ref().map_or_else(Vec::new, |dir| {
            let file = dir.join(name);
            println!("cargo:rerun-if-changed={}", file.display());
            std::fs::read(file).expect("programme à installer")
        });
        std::fs::write(to.join(name), bytes).expect("copie du programme");
    }
}
