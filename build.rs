// Intègre le manifeste de l'exécutable (`assets/spacefiles.manifest`) : `longPathAware` lève la limite de 259 caractères des API
// Win32 sans préfixe `\\?\` (S3-01). Le DPI reste déclaré à l'exécution (`SetProcessDpiAwarenessContext` dans main.rs), la version
// n'est pas dans le manifeste.
// - MSVC : l'éditeur de liens le fait lui-même (/MANIFESTINPUT).
// - GNU (la cible du PC de l'auteur, sans windres ni gcc) : on écrit en Rust pur, dans OUT_DIR, un objet COFF x86-64 dont la section
//   `.rsrc` contient la ressource RT_MANIFEST (S5-01 : l'exe installé n'avait aucun manifeste). Aucune dépendance ni outil externe.
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=assets/spacefiles.manifest");
    println!("cargo:rerun-if-changed=build.rs");
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
    match std::env::var("CARGO_CFG_TARGET_ENV").as_deref() {
        Ok("msvc") => {
            println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
            // Barres obliques : l'éditeur de liens les accepte, et elles évitent tout échappement
            println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{dir}/assets/spacefiles.manifest");
        }
        Ok("gnu") if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64") => {
            let manifeste = std::fs::read(Path::new(&dir).join("assets/spacefiles.manifest"))
                .expect("assets/spacefiles.manifest illisible");
            let sortie = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("manifeste-rsrc.o");
            std::fs::write(&sortie, objet_coff_manifeste(&manifeste)).expect("écriture de l'objet COFF du manifeste");
            println!("cargo:rustc-link-arg-bins={}", sortie.display());
        }
        _ => {}
    }
}

fn u16le(v: &mut Vec<u8>, x: u16) {
    v.extend_from_slice(&x.to_le_bytes());
}
fn u32le(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_le_bytes());
}

/// Objet COFF AMD64 d'une seule section `.rsrc` : arbre de ressources PE à trois niveaux (type 24 = RT_MANIFEST, nom 1,
/// langue 0) puis l'entrée de données. Le RVA de l'entrée de données est une relocation IMAGE_REL_AMD64_ADDR32NB (3) :
/// l'éditeur de liens y met l'adresse finale de la donnée, relative à la base de l'image.
fn objet_coff_manifeste(manifeste: &[u8]) -> Vec<u8> {
    const OFFSET_ENTREE_DONNEES: u32 = 72; // 24 (type) + 24 (nom) + 24 (langue)
    const OFFSET_DONNEES: u32 = 88; // entrée de données de 16 octets
    let mut raw = Vec::new();
    // Répertoire d'un niveau : en-tête de 16 octets (aucune entrée nommée, une entrée par identifiant) puis l'entrée de 8 octets
    let repertoire = |raw: &mut Vec<u8>, id: u32, cible: u32| {
        u32le(raw, 0); // Characteristics
        u32le(raw, 0); // TimeDateStamp (0 : build reproductible)
        u16le(raw, 0); // MajorVersion
        u16le(raw, 0); // MinorVersion
        u16le(raw, 0); // NumberOfNamedEntries
        u16le(raw, 1); // NumberOfIdEntries
        u32le(raw, id);
        u32le(raw, cible);
    };
    repertoire(&mut raw, 24, 0x8000_0000 | 24); // type RT_MANIFEST -> sous-répertoire à 24
    repertoire(&mut raw, 1, 0x8000_0000 | 48); // nom 1 (CREATEPROCESS_MANIFEST_RESOURCE_ID) -> sous-répertoire à 48
    repertoire(&mut raw, 0, OFFSET_ENTREE_DONNEES); // langue neutre -> entrée de données (sans bit haut)
    debug_assert_eq!(raw.len() as u32, OFFSET_ENTREE_DONNEES);
    u32le(&mut raw, OFFSET_DONNEES); // RVA : complété par la relocation, l'addend reste ici
    u32le(&mut raw, manifeste.len() as u32);
    u32le(&mut raw, 0); // CodePage
    u32le(&mut raw, 0); // Reserved
    debug_assert_eq!(raw.len() as u32, OFFSET_DONNEES);
    raw.extend_from_slice(manifeste);
    while raw.len() % 4 != 0 {
        raw.push(0);
    }

    let mut o = Vec::new();
    // En-tête de fichier COFF
    let ptr_donnees = 20 + 40;
    let ptr_reloc = ptr_donnees + raw.len() as u32;
    let ptr_symboles = ptr_reloc + 10;
    u16le(&mut o, 0x8664); // IMAGE_FILE_MACHINE_AMD64
    u16le(&mut o, 1); // sections
    u32le(&mut o, 0); // TimeDateStamp
    u32le(&mut o, ptr_symboles);
    u32le(&mut o, 1); // symboles
    u16le(&mut o, 0); // pas d'en-tête optionnel
    u16le(&mut o, 0);
    // En-tête de section
    o.extend_from_slice(b".rsrc\0\0\0");
    u32le(&mut o, 0); // VirtualSize
    u32le(&mut o, 0); // VirtualAddress
    u32le(&mut o, raw.len() as u32);
    u32le(&mut o, ptr_donnees);
    u32le(&mut o, ptr_reloc);
    u32le(&mut o, 0);
    u16le(&mut o, 1); // une relocation
    u16le(&mut o, 0);
    u32le(&mut o, 0xC000_0040); // INITIALIZED_DATA | MEM_READ | MEM_WRITE
    o.extend_from_slice(&raw);
    // Relocation : ADDR32NB sur le RVA de l'entrée de données, symbole 0 (la section elle-même)
    u32le(&mut o, OFFSET_ENTREE_DONNEES);
    u32le(&mut o, 0);
    u16le(&mut o, 3);
    // Table des symboles : le symbole de section `.rsrc`
    o.extend_from_slice(b".rsrc\0\0\0");
    u32le(&mut o, 0); // Value
    u16le(&mut o, 1); // SectionNumber
    u16le(&mut o, 0); // Type
    o.push(3); // IMAGE_SYM_CLASS_STATIC
    o.push(0); // pas de symbole auxiliaire
    u32le(&mut o, 4); // table des chaînes vide (sa seule taille)
    o
}
