// Palette et mesures Nothing (en pixels indépendants de la résolution, DIP)

use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

use crate::dossier::Colonne;

pub const fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a }
}

/// Fond des fenêtres : noir pur opaque (maquette v6 `.win`), sans voile translucide ni teinte d'écran.
pub const VOILE: D2D1_COLOR_F = rgba(0, 0, 0, 1.0);
pub const BLANC: D2D1_COLOR_F = rgba(255, 255, 255, 1.0);
// Échelle de texte (maquette v6) : 100 % (valeurs), 65 % (étiquettes, dates, aides, états vides),
// 52 % réservé à « indisponible » et au texte tertiaire (4,5:1 sur le fond, vérifié par un test)
pub const BLANC_DOUX: D2D1_COLOR_F = rgba(255, 255, 255, 0.65);
pub const BLANC_FAIBLE: D2D1_COLOR_F = rgba(255, 255, 255, 0.52);
/// Traits, cadres, points de décor et pistes seulement (1,35:1 sur le fond : volontairement discret). Jamais du texte : un texte
/// lu prend `BLANC_FAIBLE` (4,5:1), un libellé indisponible `DESACTIVE` (3:1). Un test lit `rendu.rs` pour le garantir (S7-02).
pub const BLANC_TRES_FAIBLE: D2D1_COLOR_F = rgba(255, 255, 255, 0.14);
/// Libellé d'une commande indisponible (menus, QUI2-a) : environ 3:1 sur le fond, la carte et le survol, là où `BLANC_TRES_FAIBLE`
/// (1,35 à 1,53:1) le rendait illisible. Reste net sous `BLANC_FAIBLE` (52 %), donc toujours distinct d'une commande active.
pub const DESACTIVE: D2D1_COLOR_F = rgba(255, 255, 255, 0.38);
/// Voile de survol de base (maquette `--hov`, 10 %)
pub const SURVOL: D2D1_COLOR_F = rgba(255, 255, 255, 0.10);
/// Même valeur que `SURVOL` pour l'instant (maquette : un seul voile de survol) ; deux jetons gardés pour les appelants
pub const SURVOL_FORT: D2D1_COLOR_F = rgba(255, 255, 255, 0.10);
/// Reflet qui suit le curseur (lot C3) : halo de fond (9 %) et arête claire en haut (30 %, clair 18 % ; audit S6-26). Du blanc, jamais d'ambre ni de cyan ;
/// en clair `contraste()` en fait de l'encre. Les valeurs sont celles de `reflet.rs`.
pub const REFLET_FOND: D2D1_COLOR_F = rgba(255, 255, 255, crate::reflet::ALPHA_HALO);
pub const REFLET_TRAIT: D2D1_COLOR_F = rgba(255, 255, 255, crate::reflet::ALPHA_LUEUR);
pub const POINT_TRAME: D2D1_COLOR_F = rgba(255, 255, 255, 0.06);
/// Séparateurs et traits fins (maquette `--s1`, 7 %)
pub const LIGNE: D2D1_COLOR_F = rgba(255, 255, 255, 0.07);
/// Liseré supérieur (maquette `.win:before`) : blanc 55 %, opacité 70 % au dessin.
pub const LISERE_HAUT: D2D1_COLOR_F = rgba(255, 255, 255, 0.55);
pub const ACCENT: D2D1_COLOR_F = rgba(0xE8, 0xA6, 0x6B, 1.0);
/// Ligne choisie avec focus : accent à 16 %, fond discret avec un point d'accent à gauche
pub const ACCENT_SELECTION: D2D1_COLOR_F = rgba(0xE8, 0xA6, 0x6B, 0.16);
/// Vignette choisie de la grille : contour d'accent à 40 %, sur le fond `SELECTION`
pub const BORDURE_SELECTION_GRILLE: D2D1_COLOR_F = rgba(0xE8, 0xA6, 0x6B, 0.40);
/// Ligne choisie (maquette v6) : fond neutre, le trait d'accent à gauche porte la sélection
pub const SELECTION: D2D1_COLOR_F = rgba(255, 255, 255, 0.07);
/// `SELECTION` en thème clair : la maquette `--sel` vaut 6 %, alors que `LIGNE` vaut 8 % ;
/// même valeur sombre, donc un jeton clair nommé (voir `contraste_ou`).
pub const SELECTION_CLAIR: D2D1_COLOR_F = rgba(16, 16, 20, 0.06);
pub const SELECTION_TERNE: D2D1_COLOR_F = rgba(255, 255, 255, 0.04);
/// Contour de l'élément choisi dans le volet (accent à 35 %, comme `.it.cur`)
pub const ACCENT_BORD: D2D1_COLOR_F = rgba(0xE8, 0xA6, 0x6B, 0.35);
/// Carte de l'aperçu et des surfaces posées sur le fond (maquette `--card`)
pub const CARTE: D2D1_COLOR_F = rgba(0x0B, 0x0C, 0x0F, 1.0);
/// `CARTE` en thème clair : `--card: #fff`, plus clair que le fond #F7F7F8.
pub const CARTE_CLAIR: D2D1_COLOR_F = rgba(255, 255, 255, 1.0);
/// Anneau de focus clavier (maquette `--ring`) : blanc 90 % en sombre, encre 90 % en clair.
pub const ANNEAU: D2D1_COLOR_F = rgba(255, 255, 255, 0.9);
pub const ANNEAU_CLAIR: D2D1_COLOR_F = rgba(16, 16, 20, 0.9);
/// Panneau de l'aperçu (maquette `--panel`)
pub const PANNEAU: D2D1_COLOR_F = rgba(255, 255, 255, 0.025);
/// Texte sélectionné dans un champ, dossier visé par un dépôt : accent à 55 %, doit rester franc
pub const ACCENT_VISE: D2D1_COLOR_F = rgba(0xE8, 0xA6, 0x6B, 0.55);
/// Erreurs et échecs seulement (message d'erreur, disque presque plein) : toujours accompagnée d'un mot ou d'un signe
pub const ERREUR: D2D1_COLOR_F = rgba(0xF0, 0x83, 0x6B, 1.0);
/// Rouge du groupe et de la balise « rouge » (l'ancien rouge Nothing #D71921) : couleur de l'utilisateur, pas un accent
pub const GROUPE_ROUGE: D2D1_COLOR_F = rgba(0xD7, 0x19, 0x21, 1.0);
/// Texte posé sur un aplat d'accent (le blanc sur l'ambre est illisible)
pub const ENCRE_SUR_ACCENT: D2D1_COLOR_F = rgba(0x0A, 0x0A, 0x0A, 1.0);
/// Teinte « Nombre » de l'aperçu de code (ambre plus clair que l'accent). En sombre elle reste telle quelle ; en clair elle
/// vaudrait 1,79:1 sur le fond : `vers_clair` l'envoie sur l'ambre foncé de l'accent clair (6,36:1)
pub const TEINTE_NOMBRE: D2D1_COLOR_F = rgba(232, 178, 90, 1.0);
pub const CHAMP_FOND: D2D1_COLOR_F = rgba(8, 8, 8, 0.96);
/// Cyan de Pixel le jour (6 h à 18 h) : couleur d'identité de Pixel, pas une couleur d'interface, elle ne sert à rien d'autre.
/// Le soir Pixel prend `ACCENT`, la nuit `BLANC_FAIBLE`. Dessin non textuel : seuil 3:1 (informatif dans l'audit)
pub const PIXEL_JOUR: D2D1_COLOR_F = rgba(0x7F, 0xE6, 0xFF, 1.0);
/// `PIXEL_JOUR` en thème clair : `vers_clair` l'y envoie (le cyan clair sur fond clair serait invisible)
pub const PIXEL_JOUR_CLAIR: D2D1_COLOR_F = rgba(0x0B, 0x7A, 0x99, 1.0);
/// Couleurs de groupes pastel, pensées pour le fond noir (audit R49 : 2,40 / 2,25 / 1,63 / 2,03:1 sur le fond clair, sous les
/// 3:1 des éléments graphiques). `vers_clair` les envoie sur leur version foncée, de même teinte, au-dessus de 3,4:1.
pub const GROUPE_VIOLET: D2D1_COLOR_F = rgba(0xB5, 0x8C, 0xFF, 1.0);
pub const GROUPE_BLEU: D2D1_COLOR_F = rgba(0x6A, 0xA9, 0xFF, 1.0);
pub const GROUPE_VERT: D2D1_COLOR_F = rgba(0x7B, 0xD8, 0x8F, 1.0);
pub const GROUPE_AMBRE: D2D1_COLOR_F = rgba(0xE8, 0xA3, 0x17, 1.0);
/// Versions foncées en thème clair : 3,96 / 3,90 / 3,85 / 3,97:1 sur `FOND_CLAIR` (mesure de `tableau_contrastes`)
const GROUPE_VIOLET_CLAIR: D2D1_COLOR_F = rgba(0x8B, 0x5C, 0xF6, 1.0);
const GROUPE_BLEU_CLAIR: D2D1_COLOR_F = rgba(0x2F, 0x7B, 0xE0, 1.0);
const GROUPE_VERT_CLAIR: D2D1_COLOR_F = rgba(0x27, 0x8F, 0x43, 1.0);
const GROUPE_AMBRE_CLAIR: D2D1_COLOR_F = rgba(0xA8, 0x6F, 0x00, 1.0);
/// Disque posé sous la case à cocher d'une vignette de la grille (survol, sélection multiple). Même valeur qu'un voile de
/// fond modal : c'est pourquoi `contraste_ou` lui donne sa valeur claire par jeton au lieu de la deviner à la teinte.
pub const DISQUE_CASE: D2D1_COLOR_F = rgba(0, 0, 0, 0.55);
/// `DISQUE_CASE` en thème clair : surface claire translucide (l'encre de la case reste lisible dessus)
pub const DISQUE_CASE_CLAIR: D2D1_COLOR_F = rgba(247, 247, 248, 0.85);

// ── Jetons ajoutés par l'audit S7 (S7-06) : valeurs inchangées, seulement nommées (avant : écrites en dur dans `rendu.rs`) ──
/// Voiles posés sous une modale (noir translucide, jamais transformé en thème clair : `vers_clair` laisse alpha < 0,9 noir).
/// Quatre rôles, quatre alphas voulus : la galerie plein écran cache la liste, la palette la laisse deviner.
pub const VOILE_MODAL_GALERIE: D2D1_COLOR_F = rgba(0, 0, 0, 0.88);
pub const VOILE_MODAL_PALETTE: D2D1_COLOR_F = rgba(0, 0, 0, 0.45);
/// Alpha de base du voile des conflits de copie (multiplié par l'avancement du fondu quand le cadre s'anime)
pub const VOILE_MODAL_CONFLIT: D2D1_COLOR_F = rgba(0, 0, 0, 0.6);
/// Voile du panneau de lot et des formulaires
pub const VOILE_MODAL_LOT: D2D1_COLOR_F = rgba(0, 0, 0, 0.55);
/// Carte des menus flottants (presque noire, alpha 0,98 ; le bandeau d'aide d'une section de liste la prend à 0,95) :
/// `vers_clair` en fait la surface claire, alpha gardé
pub const CARTE_MENU: D2D1_COLOR_F = rgba(16, 16, 16, 0.98);
/// Gris du groupe et de la balise « grise » : couleur de l'utilisateur (donnée), inchangée en thème clair : 3,14:1 sur le fond
/// clair, au-dessus des 3:1 d'un élément graphique (test `gris_et_filets_tiennent_leur_role`)
pub const GRIS_GROUPE: D2D1_COLOR_F = rgba(140, 140, 140, 1.0);
/// Fond du segment de la vue montrée (page ESPACE) : plus net que `SELECTION` (7 %), qui se confondait avec le fond de la page
pub const ESPACE_SEGMENT_ACTIF: D2D1_COLOR_F = rgba(255, 255, 255, 0.20);
pub const ESPACE_SEGMENT_ACTIF_CLAIR: D2D1_COLOR_F = rgba(16, 16, 20, 0.14);

// ── Couleurs de genre de la page ESPACE (S7-01, S7-17) : 9 teintes sourdes pour le noir, chacune avec sa version foncée pour
// le thème clair (même teinte, 3,3:1 au moins sur #F7F7F8 : élément graphique, WCAG 1.4.11). `vers_clair` fait la bascule. ──
pub const GENRE_DOSSIER: D2D1_COLOR_F = rgba(150, 165, 195, 1.0);
pub const GENRE_IMAGE: D2D1_COLOR_F = rgba(80, 200, 170, 1.0);
pub const GENRE_VIDEO: D2D1_COLOR_F = rgba(175, 125, 235, 1.0);
pub const GENRE_AUDIO: D2D1_COLOR_F = rgba(235, 120, 175, 1.0);
pub const GENRE_DOCUMENT: D2D1_COLOR_F = rgba(100, 160, 240, 1.0);
pub const GENRE_ARCHIVE: D2D1_COLOR_F = rgba(230, 190, 90, 1.0);
pub const GENRE_CODE: D2D1_COLOR_F = rgba(120, 210, 110, 1.0);
pub const GENRE_PROGRAMME: D2D1_COLOR_F = rgba(235, 125, 95, 1.0);
pub const GENRE_AUTRE: D2D1_COLOR_F = rgba(165, 165, 165, 1.0);
const GENRE_DOSSIER_CLAIR: D2D1_COLOR_F = rgba(123, 135, 160, 1.0);
const GENRE_IMAGE_CLAIR: D2D1_COLOR_F = rgba(60, 150, 128, 1.0);
const GENRE_VIDEO_CLAIR: D2D1_COLOR_F = rgba(159, 114, 214, 1.0);
const GENRE_AUDIO_CLAIR: D2D1_COLOR_F = rgba(202, 103, 150, 1.0);
const GENRE_DOCUMENT_CLAIR: D2D1_COLOR_F = rgba(86, 138, 206, 1.0);
const GENRE_ARCHIVE_CLAIR: D2D1_COLOR_F = rgba(161, 133, 63, 1.0);
const GENRE_CODE_CLAIR: D2D1_COLOR_F = rgba(86, 151, 79, 1.0);
const GENRE_PROGRAMME_CLAIR: D2D1_COLOR_F = rgba(204, 109, 83, 1.0);
const GENRE_AUTRE_CLAIR: D2D1_COLOR_F = rgba(135, 135, 135, 1.0);
/// (nom, teinte sombre, teinte claire) des 9 genres
pub(crate) const GENRES: [(&str, D2D1_COLOR_F, D2D1_COLOR_F); 9] = [
    ("DOSSIER", GENRE_DOSSIER, GENRE_DOSSIER_CLAIR),
    ("IMAGE", GENRE_IMAGE, GENRE_IMAGE_CLAIR),
    ("VIDÉO", GENRE_VIDEO, GENRE_VIDEO_CLAIR),
    ("AUDIO", GENRE_AUDIO, GENRE_AUDIO_CLAIR),
    ("DOCUMENT", GENRE_DOCUMENT, GENRE_DOCUMENT_CLAIR),
    ("ARCHIVE", GENRE_ARCHIVE, GENRE_ARCHIVE_CLAIR),
    ("CODE", GENRE_CODE, GENRE_CODE_CLAIR),
    ("PROGRAMME", GENRE_PROGRAMME, GENRE_PROGRAMME_CLAIR),
    ("AUTRE", GENRE_AUTRE, GENRE_AUTRE_CLAIR),
];

// ── Tailles de texte en DIP (S7-04), avant « Taille du texte » (`reglages::echelle_texte`). Les formats de `rendu.rs`
// (`construire_formats`) et du terminal les lisent ici : plus de taille littérale dans leur structure. ──
/// Code de l'aperçu (JetBrains Mono)
pub const TAILLE_CODE: f32 = 11.0;
/// Libellés de l'interface, descriptions de carte, pourcentages
pub const TAILLE_PETIT: f32 = 12.0;
/// Valeurs de la liste, du volet d'aperçu ; texte du terminal (décision D-T1)
pub const TAILLE_TEXTE: f32 = 13.0;
/// Texte courant du volet et des pastilles. Écart voulu de 0,5 DIP avec `TAILLE_TEXTE` (maquette v6, décision de l'auteur du
/// 28/11/2026 : on le garde)
pub const TAILLE_VOLET: f32 = 13.5;
/// Noms de la liste, repères de structure en Doto (14 est le plancher de lisibilité de Doto), titres de carte, état vide
pub const TAILLE_LISTE: f32 = 14.0;
/// Marque, titre, nom dans l'aperçu
pub const TAILLE_TITRE: f32 = 18.0;
/// Titre de l'aperçu de la palette
pub const TAILLE_APERCU_TITRE: f32 = 20.0;
/// Chemin de la barre de navigation, titre d'une page de réglages
pub const TAILLE_PAGE: f32 = 22.0;
/// Grand « + » de l'aperçu « Nouveau dossier »
pub const TAILLE_GRAND: f32 = 34.0;

/// Titres, chiffres, étiquettes en majuscules : Doto est embarquée dans l'exe par `include_bytes!` (plus installée dans Windows),
/// puis appelée par son nom
pub const POLICE: &str = "Doto";
/// Code, terminal et touches de raccourci : embarquée dans l'exe (`assets/fonts/JetBrainsMono-Regular.ttf`)
pub const POLICE_TEXTE: &str = "JetBrains Mono";
/// Si le chargement de la police embarquée échoue : livrée avec Windows 11
pub const POLICE_TEXTE_SECOURS: &str = "Cascadia Mono";

// ── Thème clair (phase 7 lot B) ──
// Le code peint en sombre (blancs translucides sur voile noir) : le thème clair est une transformation de ces jetons au
// point de passage unique `contraste`, jamais un second jeu de constantes, pour que « même design, valeurs différentes »
// reste vrai partout (y compris les couleurs écrites en dur dans rendu.rs).

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};

use crate::eco::partage::Theme as AvisTheme;

/// Thème effectif de la fenêtre : vrai = clair. Jamais vrai sous le thème Contraste élevé de Windows (il reste prioritaire)
static CLAIR: AtomicBool = AtomicBool::new(false);
/// Thème dont la fenêtre (DWM, images) porte la marque : `a_appliquer` le compare à `CLAIR`, qu'un réglage peut avoir
/// déjà changé (`reglages::appliquer` recalcule sans connaître la fenêtre)
static APPLIQUE: AtomicBool = AtomicBool::new(false);
/// Réglage local (`ChoixTheme` en octet), posé par `reglages::appliquer`
static CHOIX_LOCAL: AtomicU8 = AtomicU8::new(0);

pub fn clair() -> bool {
    CLAIR.load(Ordering::Relaxed)
}

/// Couleur de fond opaque de la fenêtre en `COLORREF` (0x00BBGGRR), pour peindre en GDI quand Direct2D n'a pas pu dessiner :
/// noir en thème sombre, `FOND_CLAIR` en thème clair
pub fn fond_fenetre_colorref() -> u32 {
    if clair() {
        let (r, g, b) = FOND_CLAIR;
        (b as u32) << 16 | (g as u32) << 8 | r as u32
    } else {
        0
    }
}

/// Réglage `theme` de `reglages.toml`
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ChoixTheme {
    /// Suit l'avis de `shared.json` s'il y en a un, sinon sombre
    #[default]
    Auto,
    Sombre,
    Clair,
    /// Suit le thème des applications de Windows
    Systeme,
}

impl ChoixTheme {
    pub const TOUS: [ChoixTheme; 4] = [ChoixTheme::Auto, ChoixTheme::Sombre, ChoixTheme::Clair, ChoixTheme::Systeme];

    pub fn cle(self) -> &'static str {
        match self {
            ChoixTheme::Auto => "auto",
            ChoixTheme::Sombre => "sombre",
            ChoixTheme::Clair => "clair",
            ChoixTheme::Systeme => "systeme",
        }
    }

    /// Valeur inconnue : `Auto` (jamais d'erreur sur un fichier retouché à la main)
    pub fn depuis_cle(cle: &str) -> Self {
        let cle = cle.trim().to_lowercase();
        Self::TOUS.into_iter().find(|c| c.cle() == cle).unwrap_or_default()
    }

    pub fn libelle(self) -> &'static str {
        match self {
            ChoixTheme::Auto => "Auto",
            ChoixTheme::Sombre => "Sombre",
            ChoixTheme::Clair => "Clair",
            ChoixTheme::Systeme => "Système",
        }
    }
}

/// Précédence du thème (phase 5) : réglage local explicite > avis de `shared.json` > Windows > sombre. Vrai = clair.
/// `Auto` suit l'avis partagé (`system` renvoie à Windows), sinon sombre ; `Systeme` suit Windows.
pub fn theme_effectif(local: ChoixTheme, avis_partage: Option<AvisTheme>, windows_clair: bool) -> bool {
    match local {
        ChoixTheme::Sombre => false,
        ChoixTheme::Clair => true,
        ChoixTheme::Systeme => windows_clair,
        ChoixTheme::Auto => match avis_partage {
            Some(AvisTheme::Light) => true,
            Some(AvisTheme::System) => windows_clair,
            Some(AvisTheme::Dark) | None => false,
        },
    }
}

/// Les applications de Windows sont en thème clair (`AppsUseLightTheme`). Sans registre (`SPACEFILES_SANS_REGISTRE=1`),
/// ou valeur absente : sombre, le thème par défaut de SpaceFiles.
fn windows_clair() -> bool {
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    if crate::defaut::sans_registre() {
        return false;
    }
    let mut v = 0u32;
    let mut taille = 4u32;
    let cle = windows::core::HSTRING::from(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    // SAFETY: `v` est un u32 local de 4 octets, taille annoncée 4 ; RRF_RT_REG_DWORD n'écrit rien d'autre
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, &cle, &windows::core::HSTRING::from("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as *mut _), Some(&mut taille)) };
    r.is_ok() && v != 0
}

/// Mémorise le réglage local `theme` (appelé par `reglages::appliquer`, avant `recalculer`)
pub fn fixer_choix(c: ChoixTheme) {
    CHOIX_LOCAL.store(c as u8, Ordering::Relaxed);
}

/// Recalcule le thème effectif (réglage local, avis partagé relu au plus une fois par seconde, Windows) ; vrai s'il a
/// changé. La fenêtre se cale ensuite avec `a_appliquer`.
pub fn recalculer() -> bool {
    let local = ChoixTheme::TOUS[(CHOIX_LOCAL.load(Ordering::Relaxed) as usize).min(3)];
    let avis = crate::eco::partage::theme_partage();
    let veut_windows = local == ChoixTheme::Systeme || (local == ChoixTheme::Auto && avis == Some(AvisTheme::System));
    let clair = theme_effectif(local, avis, veut_windows && windows_clair()) && !crate::reglages::CONTRASTE_WINDOWS.load(Ordering::Relaxed);
    CLAIR.swap(clair, Ordering::Relaxed) != clair
}

/// Vrai si le thème effectif diffère de celui que la fenêtre porte ; l'appelant règle alors DWM, recrée les images fixes et
/// invalide. Au démarrage, appelée une fois après le réglage initial de DWM pour caler la marque.
pub fn a_appliquer() -> bool {
    let c = clair();
    APPLIQUE.swap(c, Ordering::Relaxed) != c
}

/// Valeurs du thème clair (maquette `.win[data-t=light]`)
const ENCRE_CLAIRE: (u8, u8, u8) = (16, 16, 20);
const FOND_CLAIR: (u8, u8, u8) = (247, 247, 248);
pub const ACCENT_CLAIR: D2D1_COLOR_F = rgba(0x8A, 0x52, 0x17, 1.0);
/// #A33A26 (et non #B3402B) : sur un survol clair (encre 9 %) #B3402B ne faisait que 4,41:1, sous les 4,5:1 du texte (QUI2-b)
pub const ERREUR_CLAIRE: D2D1_COLOR_F = rgba(0xA3, 0x3A, 0x26, 1.0);
pub const BLANC_PUR: D2D1_COLOR_F = rgba(255, 255, 255, 1.0);

/// Alpha de l'encre claire pour un blanc sombre d'alpha `a`. Les paliers de la maquette sont exacts ; toute autre valeur
/// (fondus, apparition, opacités calculées) garde son alpha d'entrée, borné à [0 ; 1] : règle simple, le fondu reste un fondu.
fn alpha_encre(a: f32) -> f32 {
    // 0,30 -> 0,18 : arête haute du reflet (`reflet::ALPHA_LUEUR`), l'encre claire plus douce que le blanc sombre
    // 0,52 -> 0,63 (et non 0,60) : à 0,60 le texte tertiaire ne dépassait 4,5:1 sur un survol clair que de 0,06 (QUI2-b) ;
    // 0,38 -> 0,50 : `DESACTIVE`, environ 3:1 en clair aussi (QUI2-a)
    const PALIERS: [(f32, f32); 13] = [(1.0, 0.95), (0.75, 0.68), (0.65, 0.68), (0.55, 0.40), (0.52, 0.63), (0.38, 0.50), (0.45, 0.55), (0.30, 0.18), (0.14, 0.16), (0.10, 0.09), (0.09, 0.06), (0.07, 0.08), (0.06, 0.05)];
    PALIERS.iter().find(|(entree, _)| (a - entree).abs() < 0.005).map_or(a.clamp(0.0, 1.0), |&(_, sortie)| sortie)
}

fn meme_teinte(c: &D2D1_COLOR_F, k: &D2D1_COLOR_F) -> bool {
    (c.r - k.r).abs() < 0.002 && (c.g - k.g).abs() < 0.002 && (c.b - k.b).abs() < 0.002
}

/// Un jeton sombre vu en thème clair. Sans effet sur ce qui n'est pas listé (gris, rouge de groupe et de balise : déjà à
/// 3,1:1 ou plus ; les quatre pastels violet, bleu, vert et ambre, et les 9 couleurs de genre, sont assombris).
pub fn vers_clair(c: &D2D1_COLOR_F) -> D2D1_COLOR_F {
    let avec_alpha = |k: (u8, u8, u8), a: f32| rgba(k.0, k.1, k.2, a);
    // Texte posé sur un aplat d'accent : alpha 1 exactement (le VOILE a la même teinte mais 0,92)
    if meme_teinte(c, &ENCRE_SUR_ACCENT) && c.a >= 0.99 {
        return D2D1_COLOR_F { a: c.a, ..BLANC_PUR };
    }
    if meme_teinte(c, &ACCENT) {
        return D2D1_COLOR_F { a: c.a, ..ACCENT_CLAIR };
    }
    if meme_teinte(c, &ERREUR) {
        return D2D1_COLOR_F { a: c.a, ..ERREUR_CLAIRE };
    }
    if meme_teinte(c, &TEINTE_NOMBRE) {
        return D2D1_COLOR_F { a: c.a, ..ACCENT_CLAIR };
    }
    if meme_teinte(c, &PIXEL_JOUR) {
        return D2D1_COLOR_F { a: c.a, ..PIXEL_JOUR_CLAIR };
    }
    for (sombre, clair) in [(&GROUPE_VIOLET, &GROUPE_VIOLET_CLAIR), (&GROUPE_BLEU, &GROUPE_BLEU_CLAIR), (&GROUPE_VERT, &GROUPE_VERT_CLAIR), (&GROUPE_AMBRE, &GROUPE_AMBRE_CLAIR)] {
        if meme_teinte(c, sombre) {
            return D2D1_COLOR_F { a: c.a, ..*clair };
        }
    }
    // Couleurs de genre de la page ESPACE (S7-01) : même teinte, version foncée ; l'alpha d'entrée est gardé
    for (_, sombre, clair) in &GENRES {
        if meme_teinte(c, sombre) {
            return D2D1_COLOR_F { a: c.a, ..*clair };
        }
    }
    if c.r > 0.99 && c.g > 0.99 && c.b > 0.99 {
        return avec_alpha(ENCRE_CLAIRE, alpha_encre(c.a));
    }
    // Surfaces presque noires et presque opaques : voile, champs, cartes de menu. Les ombres et les voiles de fond
    // modaux (noir translucide, alpha < 0,9) restent noirs.
    if c.r < 0.1 && c.g < 0.1 && c.b < 0.1 && c.a >= 0.9 {
        return if meme_teinte(c, &CHAMP_FOND) { D2D1_COLOR_F { a: c.a, ..BLANC_PUR } } else { avec_alpha(FOND_CLAIR, c.a) };
    }
    *c
}

/// Couleur peinte une fois pour toutes (icônes et trame en images, créées avec la cible) : suit le thème, mais pas le
/// contraste renforcé ni le thème Contraste élevé de Windows (comme avant)
pub fn teinte_fixe(c: &D2D1_COLOR_F) -> D2D1_COLOR_F {
    if clair() { vers_clair(c) } else { *c }
}

/// Point de passage unique de toute couleur avant le pinceau (`rendu.rs`, `couleur`) : thème clair, contraste renforcé,
/// thème Contraste élevé de Windows. En sombre sans contraste, la couleur sort inchangée (au bit près).
pub fn contraste(c: &D2D1_COLOR_F) -> D2D1_COLOR_F {
    use crate::reglages::{CONTRASTE, CONTRASTE_WINDOWS};
    transformer(c, clair(), CONTRASTE.load(Ordering::Relaxed), CONTRASTE_WINDOWS.load(Ordering::Relaxed))
}

/// Comme `contraste` sans le palier du contraste renforcé (qui presque triplerait le halo du reflet : 9 % deviendrait 20 %) :
/// thème clair oui, renforcé non. Contraste élevé de Windows : le reflet n'existe pas, donc jamais appelée dans ce cas.
pub fn sans_renfort(c: &D2D1_COLOR_F) -> D2D1_COLOR_F {
    transformer(c, clair(), false, false)
}

/// Comme `contraste`, mais en thème clair la couleur est `en_clair` (jeton nommé) au lieu de la transformation par teinte :
/// pour les couleurs dont la valeur sombre est ambiguë (noir translucide de disque, identique à un voile de fond)
pub fn contraste_ou(c: &D2D1_COLOR_F, en_clair: &D2D1_COLOR_F) -> D2D1_COLOR_F {
    use crate::reglages::{CONTRASTE, CONTRASTE_WINDOWS};
    transformer_ou(c, en_clair, clair(), CONTRASTE.load(Ordering::Relaxed), CONTRASTE_WINDOWS.load(Ordering::Relaxed))
}

fn transformer_ou(c: &D2D1_COLOR_F, en_clair: &D2D1_COLOR_F, clair: bool, renforce: bool, windows: bool) -> D2D1_COLOR_F {
    if clair && !windows {
        return *en_clair;
    }
    transformer(c, clair, renforce, windows)
}

fn identique(a: &D2D1_COLOR_F, b: &D2D1_COLOR_F) -> bool {
    a.r.to_bits() == b.r.to_bits() && a.g.to_bits() == b.g.to_bits() && a.b.to_bits() == b.b.to_bits() && a.a.to_bits() == b.a.to_bits()
}

/// Cœur de `contraste`, état passé en paramètres (testable sans état global). Contraste élevé de Windows d'abord : ni thème
/// clair ni accent ne s'appliquent s'il est actif.
pub(crate) fn transformer(c: &D2D1_COLOR_F, clair: bool, renforce: bool, windows: bool) -> D2D1_COLOR_F {
    if windows {
        return contraste_avec(c, true);
    }
    if clair {
        let x = vers_clair(c);
        // Contraste renforcé : les paliers d'alpha du sombre, lus sur la couleur d'origine (blanc 52 % -> 85 %, voile -> opaque),
        // pour les seules couleurs que `vers_clair` a transformées : un voile modal noir translucide n'est pas rendu opaque
        return if renforce && !identique(&x, c) { D2D1_COLOR_F { a: contraste_avec(c, false).a, ..x } } else { x };
    }
    if renforce {
        return contraste_avec(c, false);
    }
    *c
}

/// Couleurs système du thème Contraste élevé de Windows, lues une fois par appel (un `GetSysColor` par entrée) et passées en
/// bloc à `contraste_avec_palette` : le calcul se teste ainsi avec une palette simulée, sans appel système.
#[derive(Clone, Copy)]
pub(crate) struct PaletteContraste {
    pub fenetre: D2D1_COLOR_F,
    pub texte: D2D1_COLOR_F,
    pub lien: D2D1_COLOR_F,
    pub choix: D2D1_COLOR_F,
    pub texte_choix: D2D1_COLOR_F,
}

/// Palette réelle du thème Contraste élevé : `COLOR_WINDOW`, `COLOR_WINDOWTEXT`, `COLOR_HOTLIGHT`, `COLOR_HIGHLIGHT`, `COLOR_HIGHLIGHTTEXT`.
fn palette_systeme() -> PaletteContraste {
    use windows::Win32::Graphics::Gdi::{GetSysColor, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_HOTLIGHT, COLOR_WINDOW, COLOR_WINDOWTEXT};
    let couleur = |i| {
        // SAFETY: GetSysColor lit une table du système, sans pointeur ; valeur COLORREF 0x00BBGGRR
        let v = unsafe { GetSysColor(i) };
        rgba((v & 0xFF) as u8, (v >> 8 & 0xFF) as u8, (v >> 16 & 0xFF) as u8, 1.0)
    };
    PaletteContraste { fenetre: couleur(COLOR_WINDOW), texte: couleur(COLOR_WINDOWTEXT), lien: couleur(COLOR_HOTLIGHT), choix: couleur(COLOR_HIGHLIGHT), texte_choix: couleur(COLOR_HIGHLIGHTTEXT) }
}

/// Texte d'une ligne choisie : `COLOR_HIGHLIGHTTEXT` en Contraste élevé (le fond de la ligne y est `COLOR_HIGHLIGHT`, voir
/// `contraste_avec_palette`), sinon la couleur `normal` passée au thème comme partout.
pub fn texte_ligne_choisie(normal: &D2D1_COLOR_F) -> D2D1_COLOR_F {
    if crate::reglages::CONTRASTE_WINDOWS.load(Ordering::Relaxed) {
        palette_systeme().texte_choix
    } else {
        contraste(normal)
    }
}

/// Le Contraste élevé de Windows est-il actif ?
pub fn contraste_windows_actif() -> bool {
    crate::reglages::CONTRASTE_WINDOWS.load(Ordering::Relaxed)
}

/// Accent ou erreur dont l'alpha varie à l'image (animation, fondu) : en Contraste élevé la couleur est décidée une fois sur le
/// rôle opaque (`COLOR_HOTLIGHT`), puis l'alpha d'animation s'applique. Sans cela l'alpha changeant faisait passer la teinte d'un
/// rôle à l'autre (`COLOR_HOTLIGHT`, `COLOR_HIGHLIGHT`) à chaque image. Hors Contraste élevé : `contraste` ordinaire.
pub fn contraste_anime(role: &D2D1_COLOR_F, alpha: f32) -> D2D1_COLOR_F {
    if contraste_windows_actif() {
        return contraste_anime_palette(role, alpha, &palette_systeme());
    }
    contraste(&D2D1_COLOR_F { a: alpha, ..*role })
}

/// `contraste_anime` pour une palette donnée (testable sans état global).
pub(crate) fn contraste_anime_palette(role: &D2D1_COLOR_F, alpha: f32, p: &PaletteContraste) -> D2D1_COLOR_F {
    let base = contraste_avec_palette(&D2D1_COLOR_F { a: 1.0, ..*role }, p);
    D2D1_COLOR_F { a: base.a * alpha.clamp(0.0, 1.0), ..base }
}

/// Un accent translucide plus faible que ce seuil est un fond de ligne choisie (`ACCENT_SELECTION`, 16 %) : en Contraste élevé
/// il devient `COLOR_HIGHLIGHT` plein, avec `COLOR_HIGHLIGHTTEXT` pour le texte (`texte_ligne_choisie`).
const ACCENT_FOND_MAX: f32 = 0.25;
/// En dessous de ce seuil, un accent translucide est un voile (rectangle de lasso, `ACCENT` à 10 %) posé sur des lignes : en
/// Contraste élevé il prend `COLOR_HIGHLIGHT` mais garde son alpha, sinon l'aplat opaque masquerait les lignes dessous.
const ACCENT_VOILE_MAX: f32 = 0.12;
/// À partir de ce seuil, un accent translucide est un fond de sélection de texte (`ACCENT_VISE`, 55 %) : il garde son alpha sur
/// `COLOR_HIGHLIGHT`, de sorte que le texte `COLOR_WINDOWTEXT` reste lisible dessous. Entre les deux seuils (`ACCENT_BORD` 35 %,
/// `BORDURE_SELECTION_GRILLE` 40 %) ce sont des traits : `COLOR_HOTLIGHT` plein.
pub(crate) const ACCENT_SELECTION_TEXTE_MIN: f32 = 0.5;
/// Zone interdite à un fond de sélection de texte : entre `ACCENT_FOND_MAX` et `ACCENT_SELECTION_TEXTE_MIN` le Contraste élevé
/// peint `COLOR_HOTLIGHT` opaque sous le texte (voir `contraste_avec_palette`).
#[cfg(test)]
pub(crate) fn alpha_fond_selection_texte_valide(a: f32) -> bool {
    a >= ACCENT_SELECTION_TEXTE_MIN
}

/// Contraste renforcé : les blancs translucides (textes secondaires, traits, survols, trame) deviennent francs et le voile
/// opaque. L'accent, l'erreur et les couleurs de groupes gardent leur teinte. Le drapeau Contraste élevé de Windows est
/// passé en paramètre (testable sans état global) : vrai, les couleurs viennent du système.
fn contraste_avec(c: &D2D1_COLOR_F, contraste_windows: bool) -> D2D1_COLOR_F {
    if contraste_windows {
        return contraste_avec_palette(c, &palette_systeme());
    }
    contraste_renforce(c)
}

/// Thème Contraste élevé de Windows : fond, texte et accent viennent des couleurs que l'utilisateur a choisies (`p`). L'accent
/// suit son rôle : trait plein `COLOR_HOTLIGHT`, fond de ligne choisie `COLOR_HIGHLIGHT`, fond de sélection de texte `COLOR_HIGHLIGHT`
/// à alpha conservé (jamais un aplat `COLOR_HOTLIGHT` sous un texte, illisible selon le thème choisi).
pub(crate) fn contraste_avec_palette(c: &D2D1_COLOR_F, p: &PaletteContraste) -> D2D1_COLOR_F {
    let blanc = c.r > 0.99 && c.g > 0.99 && c.b > 0.99 && c.a < 1.0;
    let voile = c.r < 0.05 && c.g < 0.05 && c.b < 0.05 && c.a > 0.5;
    let proche = |k: &D2D1_COLOR_F| (c.r - k.r).abs() < 0.02 && (c.g - k.g).abs() < 0.02 && (c.b - k.b).abs() < 0.02;
    if voile {
        return p.fenetre;
    }
    if proche(&ACCENT) || proche(&ERREUR) {
        if c.a >= 0.99 {
            return D2D1_COLOR_F { a: 1.0, ..p.lien };
        }
        // Accent translucide : son rôle se lit sur son alpha
        return if c.a < ACCENT_VOILE_MAX {
            D2D1_COLOR_F { a: c.a, ..p.choix }
        } else if c.a < ACCENT_FOND_MAX {
            p.choix
        } else if c.a >= ACCENT_SELECTION_TEXTE_MIN {
            D2D1_COLOR_F { a: c.a, ..p.choix }
        } else {
            p.lien
        };
    }
    if blanc || (c.r > 0.99 && c.g > 0.99 && c.b > 0.99) {
        let t = p.texte;
        let a = match c.a {
            // `DESACTIVE` : sans cette ligne il passerait à 1,0 et un libellé indisponible ressemblerait à un actif
            a if (a - DESACTIVE.a).abs() < 0.005 => 0.55,
            a if a >= 0.25 => 1.0,
            a if a >= 0.12 => 0.55,
            a if a >= 0.05 => 0.2,
            _ => 0.0,
        };
        return D2D1_COLOR_F { a, ..t };
    }
    *c
}

/// Contraste renforcé hors Contraste élevé de Windows : paliers d'alpha des blancs translucides, voile opaque.
fn contraste_renforce(c: &D2D1_COLOR_F) -> D2D1_COLOR_F {
    let blanc = c.r > 0.99 && c.g > 0.99 && c.b > 0.99 && c.a < 1.0;
    let voile = c.r < 0.05 && c.g < 0.05 && c.b < 0.05 && c.a > 0.5;
    let a = if voile {
        1.0
    } else if blanc {
        match c.a {
            a if a >= 0.6 => 1.0,
            a if a >= 0.25 => 0.85,
            a if a >= 0.12 => 0.55,
            a if a >= 0.09 => 0.4,
            a if a >= 0.05 => 0.2,
            _ => 0.0,
        }
    } else {
        c.a
    };
    D2D1_COLOR_F { a, ..*c }
}

pub const HAUTEUR_TITRE: f32 = 52.0;
/// Largeur du volet quand il est affiché. Le reste du code passe par `largeur_volet()`.
pub const LARGEUR_VOLET: f32 = 268.0;
/// Seuil du responsive de la maquette (`@media (max-width:1100px)`) et largeur du volet à ce seuil.
pub const LARGEUR_ETROITE: f32 = 1100.0;
pub const LARGEUR_VOLET_ETROIT: f32 = 240.0;
/// Dernière largeur client vue au dessin (DIP), pour les appels sans largeur des messages souris.
static ETROIT: AtomicBool = AtomicBool::new(false);

/// Mémorise la largeur client (DIP) avant le calcul de la disposition. Le responsive ne change pas le réglage utilisateur.
pub fn memoriser_largeur(l: f32) {
    ETROIT.store(l <= LARGEUR_ETROITE, Ordering::Relaxed);
}

/// Largeur du volet pour une largeur de fenêtre donnée : nulle en mode Essentiel, 240 px à 1100 px ou moins.
pub fn largeur_volet_pour(l: f32, essentiel: bool) -> f32 {
    if essentiel {
        0.0
    } else if l <= LARGEUR_ETROITE {
        LARGEUR_VOLET_ETROIT
    } else {
        LARGEUR_VOLET
    }
}

/// Écart (DIP) qui fait passer une largeur juste au-dessus du seuil `LARGEUR_ETROITE` (le seuil est inclus dans le mode étroit).
const PAS_HORS_ETROIT: f32 = 1.0;

/// Largeur voulue du volet (la cible de l'animation) : nulle en mode Essentiel (F9), où il est replié et laisse toute la place à la liste
pub fn largeur_volet_cible() -> f32 {
    let essentiel = crate::app::ESSENTIEL.load(std::sync::atomic::Ordering::Relaxed);
    largeur_volet_pour(if ETROIT.load(Ordering::Relaxed) { LARGEUR_ETROITE } else { LARGEUR_ETROITE + PAS_HORS_ETROIT }, essentiel)
}

/// Largeur du volet et de l'aperçu **telles qu'affichées** pendant leur glissement (lot 12D, `.body` de la maquette : colonnes de la
/// grille en 500 ms au ressort). Bits d'un `f32` ; `u32::MAX` (un NaN) = pas d'animation, on prend la cible. Posées par le rendu à
/// chaque image avant le calcul de la disposition, lues partout où la largeur sert (dessin, zones de clic, colonnes).
static VOLET_AFFICHE: AtomicU32 = AtomicU32::new(u32::MAX);
static APERCU_AFFICHE: AtomicU32 = AtomicU32::new(u32::MAX);

fn lire_affiche(a: &AtomicU32) -> Option<f32> {
    let v = f32::from_bits(a.load(Ordering::Relaxed));
    (!v.is_nan()).then_some(v)
}

/// Pose les largeurs affichées du volet et de l'aperçu ; `None` : retour à la cible (repos, mouvement réduit)
pub fn poser_largeurs_affichees(volet: Option<f32>, apercu: Option<f32>) {
    VOLET_AFFICHE.store(volet.map_or(u32::MAX, f32::to_bits), Ordering::Relaxed);
    APERCU_AFFICHE.store(apercu.map_or(u32::MAX, f32::to_bits), Ordering::Relaxed);
}

/// Largeur utile du volet : celle qui est affichée (en glissement) ou sa cible
pub fn largeur_volet() -> f32 {
    lire_affiche(&VOLET_AFFICHE).map_or_else(largeur_volet_cible, |v| v.max(0.0))
}

/// L'aperçu reste un réglage utilisateur, mais il est masqué par le responsive à 1100 px et moins.
pub fn apercu_visible_pour(l: f32, demande: bool) -> bool {
    demande && l > LARGEUR_ETROITE
}
pub const PAS_TRAME: f32 = 10.0;
pub const BORD_REDIM: f32 = 6.0;
/// Boutons de fenêtre (réduire, agrandir, fermer), alignés à droite
pub const BOUTON_LARGEUR: f32 = 40.0;

// Volet de gauche : en-tête FAVORIS, favoris, espace, en-tête DISQUES, disques
pub const VOLET_Y: f32 = HAUTEUR_TITRE + 12.0;
pub const VOLET_ENTETE: f32 = 30.0;
/// Hauteur d'une ligne du volet : 38 DIP, ou 30 en volet dense (réglage DENSITE DU VOLET)
pub fn volet_ligne() -> f32 {
    if crate::reglages::VOLET_DENSE.load(std::sync::atomic::Ordering::Relaxed) { 30.0 } else { 38.0 }
}
pub const VOLET_ESPACE: f32 = 12.0;
/// Marge intérieure du volet (maquette v6 : padding 12)
pub const VOLET_PAD: f32 = 12.0;
/// Pas d'une ligne de disque dans le volet (nom, jauge, place libre) : 68, soit 64 visibles (multiple de 4), sans carte (lot 5)
pub fn volet_disque() -> f32 {
    68.0 * elasticite()
}

/// Échelle des rayons de coin (décision D-4 de l'audit UI du 16/11/2026, choisie par l'auteur : 8 / 12 / 16).
/// Petit : boutons, champs, lignes ; moyen : lignes du volet, onglets, cartes de réglage ; grand : cartes et panneaux.
/// Une pilule n'a pas de jeton : son rayon est la moitié de sa hauteur (`rendu::rayon_pilule`).
pub const RAYON_PETIT: f32 = 8.0;
pub const RAYON_MOYEN: f32 = 12.0;
pub const RAYON_GRAND: f32 = 16.0;

/// Échelle d'espacement en DIP (marges, écarts, remplissages), comme `NfSpace*` de SpaceNotch. Audit S7-05 : les marges
/// locales de `rendu.rs` (8, 12, 24…) se rangent sur ces jetons ; la migration des littéraux 6, 10, 14, 36 se fait au fil
/// des lots, sans changer un pixel (les valeurs des constantes migrées sont inchangées).
#[allow(dead_code)] // échelle complète : jetons pas encore tous employés
pub const ESPACE_4: f32 = 4.0;
pub const ESPACE_8: f32 = 8.0;
#[allow(dead_code)]
pub const ESPACE_12: f32 = 12.0;
#[allow(dead_code)]
pub const ESPACE_16: f32 = 16.0;
pub const ESPACE_24: f32 = 24.0;

/// Panneau Réglages : rail de navigation de 236 DIP et marge du contenu
pub const REGLAGES_NAV: f32 = 236.0;
pub const REGLAGES_MARGE: f32 = ESPACE_24;
/// Page des réglages en cartes (maquette v6 `.pg`, `.scard`, `.sw`, `.seg`) : padding 24 / 32 de la page
pub const REGLAGES_PAD_X: f32 = 32.0;
pub const REGLAGES_PAD_Y: f32 = 24.0;
/// Carte d'un réglage : 70 de haut (62 au minimum dans la maquette, plus un titre et deux lignes de description),
/// marge haute 10, rayon 16, tuile d'icône de 36 au rayon 12
pub const REGLAGE_CARTE_H: f32 = 70.0;
pub const REGLAGE_CARTE_ECART: f32 = 10.0;
pub const REGLAGE_CARTE_RAYON: f32 = RAYON_GRAND;
pub const REGLAGE_TUILE: f32 = 36.0;
pub const REGLAGE_TUILE_RAYON: f32 = RAYON_MOYEN;
/// Interrupteur 40 x 24 (rayon 12), bille de 16 décalée de 16 quand il est actif
pub const REGLAGE_INTER_L: f32 = 40.0;
pub const REGLAGE_INTER_H: f32 = 24.0;
pub const REGLAGE_BILLE: f32 = 16.0;
/// Contrôle segmenté : hauteur, rayon du cadre
pub const REGLAGE_SEG_H: f32 = 28.0;
pub const REGLAGE_SEG_RAYON: f32 = RAYON_MOYEN;

// Barre de navigation : précédent, suivant, parent, puis le fil d'Ariane
// Bloc de 58 DIP : 14 en haut, 38 de contenu, 6 en bas. Le chemin commence donc à 52.
/// Facteur d'élasticité des zones de texte : 1,0 jusqu'à 150 % de « Taille du texte », puis proportionnel (225 % → 1,5).
/// La hauteur de maquette porte déjà un texte à 150 % ; au-delà, chaque zone grandit pour ne rien couper ni superposer.
pub fn elasticite() -> f32 {
    (crate::reglages::echelle_texte() / 1.5).max(1.0)
}
pub const NAV_Y_BASE: f32 = HAUTEUR_TITRE + 14.0;
pub fn nav_y() -> f32 {
    NAV_Y_BASE
}
pub fn nav_h() -> f32 {
    38.0 * elasticite()
}
pub const NAV_BOUTON: f32 = 32.0;
pub fn nav_x() -> f32 {
    largeur_volet() + 16.0
}
pub fn chemin_x() -> f32 {
    nav_x() + 3.0 * NAV_BOUTON + 14.0
}

// Barre d'actions rapides, sous le chemin : bloc de 56 DIP (8 + 36 + 12)
pub fn barre_y() -> f32 {
    nav_y() + nav_h() + 6.0
}
pub fn barre_h() -> f32 {
    56.0 * elasticite()
}
pub fn barre_pad_haut() -> f32 {
    8.0 * elasticite()
}

// Liste des fichiers : en-tête à 166, liste à 200
pub fn entete_y() -> f32 {
    barre_y() + barre_h()
}
pub fn entete_h() -> f32 {
    34.0 * elasticite()
}
pub fn liste_y() -> f32 {
    entete_y() + entete_h()
}
/// Hauteur d'une ligne de la liste : 30 DIP en compact, 40 DIP en confort, agrandies avec le texte au-delà de 150 %
/// (la hauteur de maquette porte déjà un texte à 150 % ; à 225 % la ligne fait 1,5 fois plus haute)
pub fn hauteur_ligne() -> f32 {
    let base = if crate::reglages::lignes_confort() { 40.0 } else { 30.0 };
    base * elasticite()
}
pub fn statut_h() -> f32 {
    36.0 * elasticite()
}

/// Amplitude du soulèvement des éléments de chrome survolés (maquette `.chrome:hover`) ; les durées sont dans `mouvement.rs`.
pub const SURVOL_DECALAGE: f32 = -2.0;

/// Courbe du ressort de la maquette (`--spring`) : x1 .2, y1 1.25, x2 .3, y2 1.
/// Retourne y pour x dans [0, 1] ; le dépassement au milieu est voulu.
pub fn ressort(x: f32) -> f32 {
    bezier(x, 0.2, 1.25, 0.3, 1.0)
}

/// `ease` du CSS (`transition` sans courbe) : cubic-bezier(.25, .1, .25, 1), celle des fondus de fond de la maquette
pub fn ease(x: f32) -> f32 {
    bezier(x, 0.25, 0.1, 0.25, 1.0)
}

/// Sortie de la maquette (`cubic-bezier(.4, 0, 1, 1)`, celle de `replay`) : part doucement, finit vite
pub fn ease_in(x: f32) -> f32 {
    bezier(x, 0.4, 0.0, 1.0, 1.0)
}

/// Mot-clé `ease-in` du CSS, `cubic-bezier(.42, 0, 1, 1)` : suppression d'une ligne (`flip`, section 4 « Mouvement et reflet » de `docs/ui/cadrage-maquette-v6.md`) et sortie d'une carte d'opération (`dropOp`)
pub fn ease_in_css(x: f32) -> f32 {
    bezier(x, 0.42, 0.0, 1.0, 1.0)
}

/// `cubic-bezier(.5, 0, .8, .4)` : fermeture de la palette (section 4 de `docs/ui/cadrage-maquette-v6.md`), part lentement et finit vite
pub fn ease_palette_fermeture(x: f32) -> f32 {
    bezier(x, 0.5, 0.0, 0.8, 0.4)
}

/// `cubic-bezier(.4, 0, .2, 1)` : fermeture de l'aperçu flottant (section 4 de `docs/ui/cadrage-maquette-v6.md`)
pub fn ease_standard(x: f32) -> f32 {
    bezier(x, 0.4, 0.0, 0.2, 1.0)
}

/// Courbe de Bézier CSS `cubic-bezier(x1, y1, x2, y2)` : y pour x dans [0, 1] (0 avant, 1 après), x cherché par dichotomie
pub fn bezier(x: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let bx = |u: f32| 3.0 * (1.0 - u).powi(2) * u * x1 + 3.0 * (1.0 - u) * u * u * x2 + u.powi(3);
    let by = |u: f32| 3.0 * (1.0 - u).powi(2) * u * y1 + 3.0 * (1.0 - u) * u * u * y2 + u.powi(3);
    let (mut bas, mut haut) = (0.0, 1.0);
    for _ in 0..24 {
        let milieu = (bas + haut) / 2.0;
        if bx(milieu) < x {
            bas = milieu;
        } else {
            haut = milieu;
        }
    }
    by((bas + haut) / 2.0)
}
/// Bande de la chronologie en points, au-dessus de la barre d'état
pub const CHRONO_H: f32 = 30.0;
pub const MARGE_LISTE: f32 = ESPACE_24;
/// Marge droite de la zone des fichiers (liste, grille, colonnes) : entre la fin des lignes et la barre de défilement ou le volet
/// d'aperçu. Elle est vide et cliquable (menu du fond, lasso, dépôt) : avec un dossier plein il n'y avait plus aucun endroit où
/// cliquer. La maquette met 16 DIP de marge (`.list{padding:8px 16px}`) ; 40 laisse une bande qu'on atteint à la souris.
pub const MARGE_LISTE_DROITE: f32 = 40.0;

/// Vide ajouté sous la dernière ligne, au bout du défilement : trois lignes, pour pouvoir cliquer le fond (menu « Coller »,
/// lasso, dépôt) même quand le dossier remplit la fenêtre
pub fn marge_basse_liste() -> f32 {
    3.0 * hauteur_ligne()
}

/// Hauteur défilable de `rangees` rangées de `hauteur_rangee` DIP, marge basse comprise
pub fn hauteur_defilable(rangees: usize, hauteur_rangee: f32) -> f32 {
    rangees as f32 * hauteur_rangee + marge_basse_liste()
}

/// Défilement maximal d'une liste de `rangees` rangées dans une fenêtre de `hauteur_liste` DIP : la marge basse peut remonter
/// jusqu'en bas de la zone visible
pub fn defilement_maximal(rangees: usize, hauteur_rangee: f32, hauteur_liste: f32) -> f32 {
    (hauteur_defilable(rangees, hauteur_rangee) - hauteur_liste).max(0.0)
}

/// Épaisseur de l'anneau de focus (blanc, 2 DIP)
pub const ANNEAU_EPAISSEUR: f32 = 2.0;

/// Rectangle (x, y, largeur, hauteur) que suit le trait de l'anneau de focus d'une capsule de liste ou de grille `capsule`.
/// Le trait est centré sur ce rectangle : en le rentrant d'une demi-épaisseur, son bord extérieur coïncide avec la capsule
/// et ne sort jamais de la ligne. Avant, l'anneau débordait de 2 DIP et le clip de la liste en rognait le haut sur la
/// première ligne (et le bas sur la dernière).
pub fn trait_anneau_dans(capsule: [f32; 4]) -> [f32; 4] {
    let d = ANNEAU_EPAISSEUR / 2.0;
    [capsule[0] + d, capsule[1] + d, (capsule[2] - 2.0 * d).max(0.0), (capsule[3] - 2.0 * d).max(0.0)]
}

/// Onglets, dans la barre de titre après le nom de l'application (et non après le volet)
pub const ONGLETS_X: f32 = 190.0;
pub const ONGLET_MIN: f32 = 130.0;
pub const ONGLET_MAX: f32 = 190.0;
pub const ONGLET_ECART: f32 = 6.0;
/// Trois icônes de 32 DIP avant les contrôles système, à droite de la barre haute
pub const BOUTON_HAUT: f32 = 32.0;
/// Lot 6 de l'audit UX (D-6) : les trois icônes et les trois contrôles système sont au même pas, 40 DIP de centre à centre
/// (32 + 8 d'écart ; contrôles de `BOUTON_LARGEUR`). Avant : 38 entre les icônes, 48 entre la dernière et « réduire ».
pub const ECART_HAUT: f32 = 8.0;
/// Jour entre la dernière icône et les contrôles système : 4 + 16 (demi-icône) + 20 (demi-contrôle) = 40, le même pas
pub const MARGE_HAUT: f32 = 4.0;
/// Volet d'aperçu à droite (Alt+P)
pub const LARGEUR_APERCU: f32 = 288.0;

/// Largeur voulue du volet d'aperçu (la cible de l'animation) : 288 DIP s'il est affiché, sinon 0
pub fn largeur_apercu_cible(l: f32, apercu: bool) -> f32 {
    if apercu_visible_pour(l, apercu) { LARGEUR_APERCU } else { 0.0 }
}

/// Largeur affichée du volet d'aperçu : en glissement la valeur posée par le rendu, sinon la cible
pub fn largeur_apercu(l: f32, apercu: bool) -> f32 {
    lire_affiche(&APERCU_AFFICHE).map_or_else(|| largeur_apercu_cible(l, apercu), |v| v.clamp(0.0, LARGEUR_APERCU))
}

/// Largeur occupée par la liste (la fenêtre moins le volet d'aperçu, tel qu'affiché)
pub fn largeur_liste(l: f32, apercu: bool) -> f32 {
    let a = largeur_apercu(l, apercu);
    if a > 0.0 {
        let essentiel = crate::app::ESSENTIEL.load(std::sync::atomic::Ordering::Relaxed);
        (l - a).max(largeur_volet_pour(l, essentiel).max(largeur_volet()) + 300.0)
    } else {
        l
    }
}

/// Colonnes de la liste pour une fenêtre de largeur `l` : (colonne, x, largeur).
/// Quand la place manque, le type puis la date disparaissent (largeur nulle) pour laisser lire le nom.
pub fn colonnes(l: f32) -> [(Colonne, f32, f32); 9] {
    use crate::reglages::{colonne_cachee, COL_DATE, COL_TAILLE, COL_TYPE};
    let date_voulue = if colonne_cachee(COL_DATE) { 0.0 } else { 190.0 };
    use crate::reglages::{colonne_montree, COL_AUTEUR, COL_DIMENSIONS, COL_DUREE, COL_ORIGINE, COL_SIGNE};
    let (mut date, mut typ, taille) = (date_voulue, if colonne_cachee(COL_TYPE) { 0.0 } else { 110.0 }, if colonne_cachee(COL_TAILLE) { 0.0 } else { 110.0 });
    let (mut origine, mut signe) = (if colonne_montree(COL_ORIGINE) { 150.0 } else { 0.0 }, if colonne_montree(COL_SIGNE) { 170.0 } else { 0.0 });
    let (mut dims, mut duree, mut auteur) = (
        if colonne_montree(COL_DIMENSIONS) { 120.0 } else { 0.0 },
        if colonne_montree(COL_DUREE) { 80.0 } else { 0.0 },
        if colonne_montree(COL_AUTEUR) { 150.0 } else { 0.0 },
    );
    let x0 = largeur_volet() + MARGE_LISTE;
    let fin = l - MARGE_LISTE_DROITE;
    const NOM_MIN: f32 = 220.0;
    let reste = |date: f32, typ: f32, dims: f32, duree: f32, auteur: f32, origine: f32, signe: f32| fin - x0 - date - typ - taille - dims - duree - auteur - origine - signe;
    // Place qui manque : l'auteur part d'abord, puis le type (l'extension se lit dans le nom), puis la
    // durée et les dimensions (demandées exprès), puis la date
    if reste(date, typ, dims, duree, auteur, origine, signe) < NOM_MIN {
        signe = 0.0;
    }
    if reste(date, typ, dims, duree, auteur, origine, signe) < NOM_MIN {
        origine = 0.0;
    }
    if reste(date, typ, dims, duree, auteur, origine, signe) < NOM_MIN {
        auteur = 0.0;
    }
    if reste(date, typ, dims, duree, auteur, origine, signe) < NOM_MIN {
        typ = 0.0;
    }
    if reste(date, typ, dims, duree, auteur, origine, signe) < NOM_MIN {
        duree = 0.0;
    }
    if reste(date, typ, dims, duree, auteur, origine, signe) < NOM_MIN {
        dims = 0.0;
    }
    if reste(date, typ, dims, duree, auteur, origine, signe) < NOM_MIN {
        date = 0.0;
    }
    let nom = reste(date, typ, dims, duree, auteur, origine, signe).max(120.0);
    // Ordre à l'écran : nom, date, type, dimensions, durée, auteur, origine, signature, taille (toujours au bout)
    let xd = x0 + nom + date + typ;
    [
        (Colonne::Nom, x0, nom),
        (Colonne::Date, x0 + nom, date),
        (Colonne::Type, x0 + nom + date, typ),
        (Colonne::Taille, xd + dims + duree + auteur + origine + signe, taille),
        (Colonne::Dimensions, xd, dims),
        (Colonne::Duree, xd + dims, duree),
        (Colonne::Auteur, xd + dims + duree, auteur),
        (Colonne::Origine, xd + dims + duree + auteur, origine),
        (Colonne::Signature, xd + dims + duree + auteur + origine, signe),
    ]
}

/// Largeur d'un panneau (en coordonnées du panneau, volet compris) : la liste entière, ou sa moitié en double panneau
pub fn largeur_panneau(ll: f32, double: bool) -> f32 {
    if double {
        largeur_volet() + ((ll - largeur_volet()) / 2.0).floor()
    } else {
        ll
    }
}

/// Retrait (DIP) de la première colonne Miller vers la gauche : le texte des lignes de `.miller` s'aligne sur celui de la liste,
/// dont les capsules débordent de la marge de ce même retrait.
const RETRAIT_MILLER: f32 = 6.0;

/// Colonnes Miller pour un panneau de largeur `l` : parent, dossier ouvert, contenu de l'élément choisi (x, largeur)
pub fn colonnes_miller(l: f32) -> [(f32, f32); 3] {
    let x0 = largeur_volet() + MARGE_LISTE - RETRAIT_MILLER;
    let total = (l - MARGE_LISTE_DROITE - x0).max(300.0);
    let a = (total * 0.28).floor();
    let b = ((total - a) / 2.0).floor();
    [(x0, a - 8.0), (x0 + a, b - 8.0), (x0 + a + b, total - a - b)]
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn anneau_de_la_premiere_ligne_reste_dans_le_clip_de_la_liste() {
        // Capsule d'une ligne de liste à defilement = 0 : fond à y + 1, hauteur - 2 ; l'anneau ne doit pas passer sous liste_y()
        for h in [30.0f32, 40.0] {
            let capsule = [100.0, liste_y() + 1.0, 600.0, h - 2.0];
            let t = trait_anneau_dans(capsule);
            let (haut, bas) = (t[1] - ANNEAU_EPAISSEUR / 2.0, t[1] + t[3] + ANNEAU_EPAISSEUR / 2.0);
            assert!(haut >= liste_y(), "le haut de l'anneau ({haut}) est sous le clip ({})", liste_y());
            assert!(bas <= liste_y() + h, "le bas de l'anneau sort de la ligne");
        }
        // Vignette de la grille en première rangée : fond à y = liste_y()
        let t = trait_anneau_dans([40.0, liste_y(), 120.0, 150.0]);
        assert!(t[1] - ANNEAU_EPAISSEUR / 2.0 >= liste_y());
        // Dernière ligne collée au bas du clip
        let bas_clip = liste_y() + 300.0;
        let t = trait_anneau_dans([100.0, bas_clip - 29.0, 600.0, 28.0]);
        assert!(t[1] + t[3] + ANNEAU_EPAISSEUR / 2.0 <= bas_clip);
    }

    #[test]
    fn marge_basse_donne_trois_lignes_de_fond_au_bout_du_defilement() {
        let h = hauteur_ligne();
        // 100 lignes dans 400 DIP : le défilement va jusqu'à ce que la marge de 3 lignes soit entièrement visible
        let max = defilement_maximal(100, h, 400.0);
        assert_eq!(max, 100.0 * h + 3.0 * h - 400.0);
        // Au bout, 3 lignes de vide sous la dernière
        assert_eq!(max + 400.0 - 100.0 * h, 3.0 * h);
        // Peu de lignes : le contenu et sa marge tiennent, pas de défilement
        assert_eq!(defilement_maximal(2, h, 400.0), 0.0);
        // Un dossier plein pile sur la hauteur défile quand même de la marge, pour qu'on puisse cliquer le fond
        let rangees = (400.0 / h) as usize;
        assert!(defilement_maximal(rangees, h, rangees as f32 * h) >= 3.0 * h - 0.01);
        assert!(hauteur_defilable(10, h) > 10.0 * h);
    }

    #[test]
    fn colonnes_laissent_la_marge_droite() {
        let l = 1200.0;
        let fin = colonnes(l).iter().filter(|c| c.2 > 0.0).map(|c| c.1 + c.2).fold(0.0f32, f32::max);
        assert!(fin <= l - MARGE_LISTE_DROITE + 0.01, "les colonnes ({fin}) mordent sur la marge droite");
        let m = colonnes_miller(l);
        assert!(m[2].0 + m[2].1 <= l - MARGE_LISTE_DROITE + 0.01);
    }

    #[test]
    fn contraste_renforce() {
        assert_eq!(contraste_avec(&BLANC_DOUX, false).a, 1.0);
        // 52 % (indisponible) devient 85 % en contraste renforcé : encore distinct du texte courant
        assert_eq!(contraste_avec(&BLANC_FAIBLE, false).a, 0.85);
        assert_eq!(contraste_avec(&POINT_TRAME, false).a, 0.2);
        assert_eq!(contraste_avec(&VOILE, false).a, 1.0);
        // L'accent et le blanc plein ne bougent pas
        assert_eq!(contraste_avec(&ACCENT_SELECTION, false).a, ACCENT_SELECTION.a);
        assert_eq!(contraste_avec(&BLANC, false).a, 1.0);
        // Le rouge de groupe garde sa teinte même en contraste renforcé
        assert_eq!(contraste_avec(&GROUPE_ROUGE, false).a, 1.0);
    }

    /// Luminance relative WCAG 
    fn luminance(c: &D2D1_COLOR_F) -> f32 {
        let lin = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
    }

    /// Rapport de contraste WCAG de `texte` (composé sur `fond` si translucide) sur `fond`
    fn rapport(texte: &D2D1_COLOR_F, fond: &D2D1_COLOR_F) -> f32 {
        let mix = |t: f32, f: f32| t * texte.a + f * (1.0 - texte.a);
        let compose = D2D1_COLOR_F { r: mix(texte.r, fond.r), g: mix(texte.g, fond.g), b: mix(texte.b, fond.b), a: 1.0 };
        let (a, b) = (luminance(&compose), luminance(fond));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// Texte secondaire et fond tels qu'ils sont sous le halo du reflet à son maximum (centre, alpha plein), après `contraste()` :
    /// le halo est posé APRÈS le texte, donc il couvre le texte comme son fond. Pire cas du lot C3. Deux couleurs opaques.
    pub(crate) fn couleurs_sous_halo(clair: bool, renforce: bool) -> (D2D1_COLOR_F, D2D1_COLOR_F) {
        let vu = |c: &D2D1_COLOR_F| transformer(c, clair, renforce, false);
        let sur = |dessus: &D2D1_COLOR_F, dessous: &D2D1_COLOR_F| {
            let mix = |d: f32, b: f32| d * dessus.a + b * (1.0 - dessus.a);
            D2D1_COLOR_F { r: mix(dessus.r, dessous.r), g: mix(dessus.g, dessous.g), b: mix(dessus.b, dessous.b), a: 1.0 }
        };
        let fond = D2D1_COLOR_F { a: 1.0, ..vu(&VOILE) };
        let halo = transformer(&REFLET_FOND, clair, false, false);
        (sur(&halo, &sur(&vu(&BLANC_DOUX), &fond)), sur(&halo, &fond))
    }

    pub(crate) fn rapport_sous_halo(clair: bool, renforce: bool) -> f32 {
        let (texte, fond) = couleurs_sous_halo(clair, renforce);
        rapport(&texte, &fond)
    }

    #[test]
    fn contrastes_wcag_des_jetons() {
        let noir = rgba(0, 0, 0, 1.0);
        let voile = D2D1_COLOR_F { a: 1.0, ..VOILE };
        for (nom, jeton) in [("ACCENT", &ACCENT), ("ERREUR", &ERREUR), ("BLANC_FAIBLE", &BLANC_FAIBLE)] {
            for (fond_nom, fond) in [("noir", &noir), ("voile", &voile)] {
                let r = rapport(jeton, fond);
                assert!(r >= 4.5, "{nom} sur {fond_nom} : {r:.2}:1 < 4,5:1");
            }
        }
        let r = rapport(&ENCRE_SUR_ACCENT, &ACCENT);
        assert!(r >= 4.5, "ENCRE_SUR_ACCENT sur ACCENT : {r:.2}:1 < 4,5:1");
    }

    #[test]
    fn jetons_distincts() {
        let egal = |a: &D2D1_COLOR_F, b: &D2D1_COLOR_F| a.r == b.r && a.g == b.g && a.b == b.b;
        assert!(!egal(&ACCENT, &ERREUR));
        assert!(!egal(&ACCENT, &GROUPE_ROUGE));
        assert!(!egal(&ERREUR, &GROUPE_ROUGE));
    }

    fn meme(a: &D2D1_COLOR_F, b: &D2D1_COLOR_F) -> bool {
        a.r == b.r && a.g == b.g && a.b == b.b && a.a == b.a
    }

    const ENCRE: D2D1_COLOR_F = rgba(16, 16, 20, 1.0);

    /// Chaque jeton nommé, vu en clair : la valeur de la maquette (`.win[data-t=light]`)
    #[test]
    fn jetons_en_theme_clair() {
        let encre = |a: f32| D2D1_COLOR_F { a, ..ENCRE };
        let attendus: [(&str, D2D1_COLOR_F, D2D1_COLOR_F); 19] = [
            ("BLANC", BLANC, encre(0.95)),
            ("BLANC_DOUX", BLANC_DOUX, encre(0.68)),
            ("BLANC_FAIBLE", BLANC_FAIBLE, encre(0.63)),
            ("DÉSACTIVÉ", DESACTIVE, encre(0.50)),
            ("BLANC_TRES_FAIBLE", BLANC_TRES_FAIBLE, encre(0.16)),
            ("SURVOL", SURVOL, encre(0.09)),
            ("SURVOL_FORT", SURVOL_FORT, encre(0.09)),
            ("POINT_TRAME", POINT_TRAME, encre(0.05)),
            ("LIGNE", LIGNE, encre(0.08)),
            ("LISERE_HAUT", LISERE_HAUT, encre(0.40)),
            ("VOILE", VOILE, rgba(247, 247, 248, 1.0)),
            ("CHAMP_FOND", CHAMP_FOND, rgba(255, 255, 255, 0.96)),
            ("ACCENT", ACCENT, rgba(0x8A, 0x52, 0x17, 1.0)),
            ("ACCENT_SELECTION", ACCENT_SELECTION, rgba(0x8A, 0x52, 0x17, 0.16)),
            ("ACCENT_VISE", ACCENT_VISE, rgba(0x8A, 0x52, 0x17, 0.55)),
            ("ERREUR", ERREUR, rgba(0xA3, 0x3A, 0x26, 1.0)),
            ("ENCRE_SUR_ACCENT", ENCRE_SUR_ACCENT, rgba(255, 255, 255, 1.0)),
            ("PIXEL_JOUR", PIXEL_JOUR, rgba(0x0B, 0x7A, 0x99, 1.0)),
            ("ANNEAU", ANNEAU, encre(0.9)),
        ];
        for (nom, jeton, clair) in attendus {
            let r = transformer(&jeton, true, false, false);
            assert!(meme(&r, &clair), "{nom} : obtenu ({}, {}, {}, {}), attendu ({}, {}, {}, {})", r.r, r.g, r.b, r.a, clair.r, clair.g, clair.b, clair.a);
        }
    }

    /// Responsive 1100 px : volet de 240 px et aperçu masqué, sans toucher au réglage `apercu`.
    #[test]
    fn responsive_du_volet_et_de_l_apercu() {
        assert_eq!(largeur_volet_pour(1440.0, false), LARGEUR_VOLET);
        assert_eq!(largeur_volet_pour(1100.0, false), LARGEUR_VOLET_ETROIT);
        assert_eq!(largeur_volet_pour(1099.0, false), LARGEUR_VOLET_ETROIT);
        assert_eq!(largeur_volet_pour(1440.0, true), 0.0, "Essentiel replie le volet");
        assert!(apercu_visible_pour(1440.0, true));
        assert!(!apercu_visible_pour(1100.0, true), "à 1100 px, l'aperçu est masqué");
        assert!(!apercu_visible_pour(1440.0, false), "le réglage reste prioritaire");
        assert_eq!(largeur_liste(1100.0, true), 1100.0);
        assert_eq!(largeur_liste(1440.0, true), 1152.0);
        assert_eq!(largeur_liste(1440.0, false), 1440.0);
    }

    /// Focus clavier : l'anneau suit la maquette `--ring` (blanc 90 % / encre 90 %).
    #[test]
    fn anneau_de_focus() {
        assert!(meme(&ANNEAU, &rgba(255, 255, 255, 0.9)));
        assert!(meme(&ANNEAU_CLAIR, &rgba(16, 16, 20, 0.9)));
        assert!(meme(&transformer(&ANNEAU, true, false, false), &ANNEAU_CLAIR));
    }

    /// Les deux jetons clairs dont la valeur sombre est ambiguë ont bien leur valeur de maquette.
    #[test]
    fn surfaces_et_selection_claires() {
        assert!(meme(&SELECTION_CLAIR, &rgba(16, 16, 20, 0.06)));
        assert!(meme(&CARTE_CLAIR, &rgba(255, 255, 255, 1.0)));
        assert!(meme(&transformer(&LIGNE, true, false, false), &rgba(16, 16, 20, 0.08)));
    }

    /// Hors paliers : l'alpha d'entrée est gardé (fondus, apparition en points), borné à [0 ; 1]
    #[test]
    fn alpha_hors_paliers_garde_son_alpha() {
        let r = transformer(&D2D1_COLOR_F { a: 0.32, ..BLANC }, true, false, false);
        assert!(meme(&r, &D2D1_COLOR_F { a: 0.32, ..ENCRE }));
        let r = transformer(&D2D1_COLOR_F { a: 0.3, ..ACCENT }, true, false, false);
        assert!(meme(&r, &D2D1_COLOR_F { a: 0.3, ..ACCENT_CLAIR }), "la teinte d'accent change, l'alpha reste");
        assert_eq!(alpha_encre(1.7), 1.0);
        assert_eq!(alpha_encre(-0.2), 0.0);
    }

    /// En sombre, sans contraste : la sortie est l'entrée, au bit près
    #[test]
    fn sombre_identique_a_l_entree() {
        let tous = [BLANC, BLANC_DOUX, BLANC_FAIBLE, BLANC_TRES_FAIBLE, SURVOL, SURVOL_FORT, POINT_TRAME, LIGNE, VOILE, CHAMP_FOND, ACCENT, ACCENT_SELECTION, ACCENT_VISE, ERREUR, ENCRE_SUR_ACCENT, PIXEL_JOUR, GROUPE_ROUGE, rgba(16, 16, 16, 0.98), rgba(0, 0, 0, 0.55), rgba(232, 178, 90, 1.0), D2D1_COLOR_F { a: 0.37, ..BLANC }];
        for c in tous {
            let r = transformer(&c, false, false, false);
            assert!(c.r.to_bits() == r.r.to_bits() && c.g.to_bits() == r.g.to_bits() && c.b.to_bits() == r.b.to_bits() && c.a.to_bits() == r.a.to_bits(), "{c:?} change en sombre");
        }
    }

    /// Audit R49 : en thème clair, aucune couleur de groupe ni de balise n'est sous 3:1 sur le fond (avant : violet 2,40, bleu
    /// 2,25, vert 1,63, ambre 2,03). Teinte et alpha restent ceux du jeton sombre ; le sombre ne change pas d'un bit.
    #[test]
    fn groupes_lisibles_en_clair() {
        let fond = rgba(247, 247, 248, 1.0);
        for (c, nom) in crate::groupes::COULEURS {
            let sombre = crate::rendu::Rendu::couleur_groupe(c);
            let vu = transformer(&sombre, true, false, false);
            assert!(rapport(&vu, &fond) >= 3.0, "groupe {nom} : {:.2}:1 en thème clair", rapport(&vu, &fond));
            assert!(meme(&transformer(&sombre, false, false, false), &sombre), "groupe {nom} change en sombre");
        }
        // L'alpha d'un fondu est gardé
        let fondu = D2D1_COLOR_F { a: 0.4, ..GROUPE_VERT };
        assert_eq!(transformer(&fondu, true, false, false).a, 0.4);
        // Une couleur proche mais autre n'est pas prise pour un groupe
        let autre = rgba(0xB5, 0x8C, 0xF0, 1.0);
        assert!(meme(&transformer(&autre, true, false, false), &autre));
    }

    /// Ce que le thème clair ne touche pas : gris et rouge de groupe, balises, ombres et voiles de fond translucides
    #[test]
    fn clair_laisse_groupes_et_ombres() {
        let intactes = [GROUPE_ROUGE, GRIS_GROUPE, rgba(0x46, 0xB8, 0x7C, 1.0), rgba(0x4C, 0x8D, 0xF6, 1.0), rgba(0, 0, 0, 0.35), rgba(0, 0, 0, 0.55), rgba(0, 0, 0, 0.18)];
        for c in intactes {
            assert!(meme(&transformer(&c, true, false, false), &c), "{c:?} doit rester inchangée en clair");
        }
        // Cartes de menu et bandeaux presque noirs et opaques : surface claire, alpha gardé
        assert!(meme(&transformer(&rgba(16, 16, 16, 0.98), true, false, false), &rgba(247, 247, 248, 0.98)));
        assert!(meme(&transformer(&rgba(0, 0, 0, 0.97), true, false, false), &rgba(247, 247, 248, 0.97)));
    }

    /// Le thème Contraste élevé de Windows passe avant le thème clair : mêmes couleurs que sans lui
    #[test]
    fn contraste_eleve_passe_avant_le_clair() {
        for c in [BLANC, BLANC_DOUX, VOILE, ACCENT, ERREUR, GROUPE_ROUGE] {
            assert!(meme(&transformer(&c, true, true, true), &transformer(&c, false, true, true)));
            assert!(meme(&transformer(&c, true, false, true), &contraste_avec(&c, true)));
        }
    }

    /// Clair + contraste renforcé : une couleur que le thème clair ne transforme pas (voile modal, ombre, groupe) garde son alpha
    #[test]
    fn renforce_clair_ne_touche_pas_aux_voiles_modaux() {
        for a in [0.35, 0.55, 0.6] {
            let c = rgba(0, 0, 0, a);
            assert!(meme(&transformer(&c, true, true, false), &c), "voile noir {a} rendu opaque");
        }
        assert!(meme(&transformer(&GROUPE_ROUGE, true, true, false), &GROUPE_ROUGE));
        // Les couleurs transformées gardent le renforcement
        assert_eq!(transformer(&VOILE, true, true, false).a, 1.0);
    }

    /// Le jeton du disque de case : valeur sombre inchangée, valeur claire = surface claire (par `contraste_ou`, état global lu
    /// ici seulement par ses deux entrées, donc on teste les constantes et la règle)
    #[test]
    fn disque_de_case_a_un_jeton_clair() {
        assert!(meme(&DISQUE_CASE, &rgba(0, 0, 0, 0.55)));
        assert!(meme(&DISQUE_CASE_CLAIR, &rgba(247, 247, 248, 0.85)));
        // Sans le jeton, la transformation par teinte le laisserait noir : c'est la raison d'être de `contraste_ou`
        assert!(meme(&transformer(&DISQUE_CASE, true, false, false), &DISQUE_CASE));
        assert!(meme(&transformer_ou(&DISQUE_CASE, &DISQUE_CASE_CLAIR, true, false, false), &DISQUE_CASE_CLAIR));
        assert!(meme(&transformer_ou(&DISQUE_CASE, &DISQUE_CASE_CLAIR, true, true, false), &DISQUE_CASE_CLAIR));
        assert!(meme(&transformer_ou(&DISQUE_CASE, &DISQUE_CASE_CLAIR, false, false, false), &DISQUE_CASE), "sombre : inchangé");
        assert!(meme(&transformer_ou(&DISQUE_CASE, &DISQUE_CASE_CLAIR, true, true, true), &contraste_avec(&DISQUE_CASE, true)), "Contraste élevé passe avant");
    }

    /// Contraste renforcé en clair : encre franche, voile opaque ; sombre renforcé inchangé
    #[test]
    fn contraste_renforce_en_clair() {
        let r = transformer(&BLANC_FAIBLE, true, true, false);
        assert!(meme(&r, &D2D1_COLOR_F { a: 0.85, ..ENCRE }));
        assert_eq!(transformer(&VOILE, true, true, false).a, 1.0);
        assert_eq!(transformer(&POINT_TRAME, true, true, false).a, 0.2);
        assert!(meme(&transformer(&BLANC_DOUX, false, true, false), &contraste_avec(&BLANC_DOUX, false)));
    }

    /// WCAG sur le fond clair #F7F7F8 : encres, accent, erreur, et blanc sur accent clair
    #[test]
    fn contrastes_wcag_du_theme_clair() {
        let fond = rgba(247, 247, 248, 1.0);
        for (nom, jeton) in [("encre principale", BLANC), ("encre secondaire", BLANC_DOUX), ("encre tertiaire", BLANC_FAIBLE), ("ACCENT clair", ACCENT), ("ERREUR claire", ERREUR)] {
            let c = transformer(&jeton, true, false, false);
            let r = rapport(&c, &fond);
            assert!(r >= 4.5, "{nom} sur #F7F7F8 : {r:.2}:1 < 4,5:1");
        }
        let accent = transformer(&ACCENT, true, false, false);
        let blanc_sur_accent = transformer(&ENCRE_SUR_ACCENT, true, false, false);
        let r = rapport(&blanc_sur_accent, &accent);
        assert!(r >= 4.5, "blanc sur ACCENT clair : {r:.2}:1 < 4,5:1");
    }

    /// Couleur `dessus` (translucide) posée sur `dessous` opaque
    fn poser(dessus: &D2D1_COLOR_F, dessous: &D2D1_COLOR_F) -> D2D1_COLOR_F {
        let mix = |d: f32, b: f32| d * dessus.a + b * (1.0 - dessus.a);
        D2D1_COLOR_F { r: mix(dessus.r, dessous.r), g: mix(dessus.g, dessous.g), b: mix(dessus.b, dessous.b), a: 1.0 }
    }

    /// QUI2-a / QUI2-b : les textes tiennent sur les fonds de survol et de sélection, pas seulement sur le fond de la fenêtre
    /// (texte courant, secondaire, tertiaire, accent, erreur : 4,5:1 ; commande indisponible : 3:1), dans les deux thèmes.
    #[test]
    fn contrastes_sur_survol_et_selection() {
        for (theme, clair) in [("sombre", false), ("clair", true)] {
            let vu = |c: &D2D1_COLOR_F| transformer(c, clair, false, false);
            let fond = D2D1_COLOR_F { a: 1.0, ..vu(&VOILE) };
            let carte = if clair { CARTE_CLAIR } else { CARTE };
            let selection = if clair { SELECTION_CLAIR } else { SELECTION };
            let fonds = [
                ("fond", fond),
                ("survol", poser(&vu(&SURVOL), &fond)),
                ("selection", poser(&vu(&selection), &fond)),
                ("accent_selection", poser(&vu(&ACCENT_SELECTION), &fond)),
            ];
            for (nom_fond, sous) in &fonds {
                for (nom, jeton) in [("BLANC", BLANC), ("BLANC_DOUX", BLANC_DOUX), ("BLANC_FAIBLE", BLANC_FAIBLE), ("ACCENT", ACCENT), ("ERREUR", ERREUR)] {
                    let r = rapport(&vu(&jeton), sous);
                    assert!(r >= 4.5, "{theme} : {nom} sur {nom_fond} : {r:.2}:1 < 4,5:1");
                }
            }
            for (nom_fond, sous) in fonds.iter().map(|(n, c)| (*n, *c)).chain([("carte", carte), ("survol sur carte", poser(&vu(&SURVOL), &carte))]) {
                let r = rapport(&vu(&DESACTIVE), &sous);
                assert!(r >= 3.0, "{theme} : DÉSACTIVÉ sur {nom_fond} : {r:.2}:1 < 3:1");
            }
        }
    }

    /// La teinte « Nombre » de l'aperçu de code : inchangée en sombre, ambre foncé de l'accent clair en clair (illisible sinon)
    #[test]
    fn teinte_nombre_lisible_en_clair() {
        assert!(meme(&TEINTE_NOMBRE, &rgba(232, 178, 90, 1.0)));
        assert!(meme(&transformer(&TEINTE_NOMBRE, false, false, false), &TEINTE_NOMBRE), "sombre : sortie inchangée");
        let clair = transformer(&TEINTE_NOMBRE, true, false, false);
        assert!(meme(&clair, &rgba(0x8A, 0x52, 0x17, 1.0)), "clair : #8A5217");
        let r = rapport(&clair, &rgba(247, 247, 248, 1.0));
        assert!(r >= 4.5, "teinte Nombre en clair : {r:.2}:1 < 4,5:1");
        // Ce que le brief reprochait à la valeur sombre posée sur le fond clair
        assert!(rapport(&TEINTE_NOMBRE, &rgba(247, 247, 248, 1.0)) < 2.0);
    }

    /// Audit des contrastes pour `tools/design/audit-contraste.ps1` (lancé avec `--ignored --nocapture`). Une ligne par paire :
    /// `PAIRE;THEME;RAPPORT;SEUIL;ETAT`. Seuil 4,5 : texte, ETAT `ECHEC` s'il est sous le seuil (le script sort alors en 1).
    /// Seuil 3,0 : couleurs de groupes et de balises, simple information (`AVERT`, jamais bloquant : ce sont des couleurs
    /// choisies par l'utilisateur). Les valeurs viennent de la transformation de thème, pas de copies.
    #[test]
    #[ignore = "audit : lancé par tools/design/audit-contraste.ps1"]
    fn tableau_contrastes() {
        let mut lignes: Vec<String> = Vec::new();
        for (theme, clair) in [("SOMBRE", false), ("CLAIR", true)] {
            let vu = |c: &D2D1_COLOR_F| transformer(c, clair, false, false);
            let fond = D2D1_COLOR_F { a: 1.0, ..vu(&VOILE) };
            let accent = vu(&ACCENT);
            let mut ajouter = |paire: &str, texte: D2D1_COLOR_F, sur: &D2D1_COLOR_F, seuil: f32, bloquant: bool| {
                let r = rapport(&texte, sur);
                let etat = if r >= seuil { "OK" } else if bloquant { "ÉCHEC" } else { "AVERT" };
                lignes.push(format!("{paire};{theme};{r:.2};{seuil:.1};{etat}"));
            };
            ajouter("ENCRE PRINCIPALE SUR FOND", vu(&BLANC), &fond, 4.5, true);
            ajouter("ENCRE SECONDAIRE SUR FOND", vu(&BLANC_DOUX), &fond, 4.5, true);
            ajouter("ENCRE TERTIAIRE SUR FOND", vu(&BLANC_FAIBLE), &fond, 4.5, true);
            ajouter("ACCENT SUR FOND", accent, &fond, 4.5, true);
            ajouter("ERREUR SUR FOND", vu(&ERREUR), &fond, 4.5, true);
            ajouter("ENCRE_SUR_ACCENT SUR ACCENT", vu(&ENCRE_SUR_ACCENT), &accent, 4.5, true);
            ajouter("TEINTE NOMBRE SUR FOND", vu(&TEINTE_NOMBRE), &fond, 4.5, true);
            // Reflet du lot C3 : texte secondaire sous le halo à son maximum (le halo couvre le texte comme son fond)
            let (texte_halo, fond_halo) = couleurs_sous_halo(clair, false);
            ajouter("ENCRE SECONDAIRE SOUS HALO MAXIMAL", texte_halo, &fond_halo, 4.5, true);
            // Pixel : un dessin, pas du texte (seuil 3:1 des éléments graphiques, informatif)
            ajouter("PIXEL JOUR SUR FOND", vu(&PIXEL_JOUR), &fond, 3.0, false);
            ajouter("PIXEL SOIR SUR FOND", accent, &fond, 3.0, false);
            for (c, nom) in crate::groupes::COULEURS {
                ajouter(&format!("GROUPE {nom} SUR FOND"), vu(&crate::rendu::Rendu::couleur_groupe(c)), &fond, 3.0, false);
            }
            use crate::outils::Balise;
            for (b, nom) in [(Balise::Rouge, "ROUGE"), (Balise::Blanc, "BLANCHE"), (Balise::Gris, "GRISE")] {
                ajouter(&format!("BALISE {nom} SUR FOND"), vu(&crate::rendu::Rendu::couleur_balise(b)), &fond, 3.0, false);
            }
        }
        println!("PAIRE;THEME;RAPPORT;SEUIL;ÉTAT");
        for l in &lignes {
            println!("{l}");
        }
        assert!(!lignes.iter().any(|l| l.ends_with(";ÉCHEC")), "une paire de texte est sous 4,5:1");
    }

    /// A3 : document `docs/ui/contraste.md`, tableau des paires texte / fond mesurées (WCAG 2.2 : 4,5:1 le texte, 3:1 les éléments
    /// graphiques) dans les quatre états du thème que le code sait calculer. Le Contraste élevé de Windows n'y figure pas : ses
    /// couleurs sont celles de l'utilisateur (`GetSysColor`), pas les nôtres.
    fn generer_contraste() -> String {
        use std::fmt::Write;
        let mut o = String::new();
        o.push_str("# Contraste des couleurs (A3, WCAG 2.2 AA)\n\n");
        o.push_str("**Ce fichier est généré par un test** (`theme.rs`, `generer_contraste`) : ne pas l'éditer à la main. Le test `tableau_de_contraste_est_a_jour` échoue si le code et ce fichier diffèrent ; pour le régénérer : `$env:SPACEFILES_REGENERER_CONTRASTE=1; cargo test --release tableau_de_contraste` (PowerShell).\n\n");
        o.push_str("Méthode : chaque couleur passe par `transformer` (le point de passage de `contraste()`), est composée sur son fond si elle est translucide, puis le rapport est `(L1 + 0,05) / (L2 + 0,05)` sur la luminance relative WCAG. Seuils : **4,5:1** pour du texte, **3:1** pour un élément graphique ou un libellé de commande indisponible (WCAG 1.4.3 exempte ce dernier ; on le tient à 3:1 par choix). Un rapport sans seuil est du décor (traits, trame) qui ne porte aucune information.\n\n");
        o.push_str("Quatre états : SOMBRE (défaut), CLAIR, et leur variante « contraste renforcé » (réglage de l'application). Le thème Contraste élevé de Windows reprend les couleurs système de l'utilisateur : rien à mesurer ici.\n\n");
        let mut hors_seuil: Vec<String> = Vec::new();
        for (etat, clair, renforce) in [("SOMBRE", false, false), ("CLAIR", true, false), ("SOMBRE, CONTRASTE RENFORCÉ", false, true), ("CLAIR, CONTRASTE RENFORCÉ", true, true)] {
            let vu = |c: &D2D1_COLOR_F| transformer(c, clair, renforce, false);
            let hex = |c: &D2D1_COLOR_F| format!("#{:02X}{:02X}{:02X}", (c.r * 255.0).round() as u8, (c.g * 255.0).round() as u8, (c.b * 255.0).round() as u8);
            let fond = D2D1_COLOR_F { a: 1.0, ..vu(&VOILE) };
            let carte = if clair { CARTE_CLAIR } else { vu(&CARTE) };
            let selection = if clair { SELECTION_CLAIR } else { SELECTION };
            let fonds = [
                ("fenêtre", fond),
                ("survol", poser(&vu(&SURVOL), &fond)),
                ("ligne choisie", poser(&vu(&selection), &fond)),
                ("ligne choisie avec focus", poser(&vu(&ACCENT_SELECTION), &fond)),
                ("carte", D2D1_COLOR_F { a: 1.0, ..carte }),
            ];
            let _ = writeln!(o, "## {etat}\n\n| Paire | Texte | Fond | Rapport | Seuil | Verdict |\n|---|---|---|---|---|---|");
            let mut ligne = |o: &mut String, paire: String, t: &D2D1_COLOR_F, f: &D2D1_COLOR_F, seuil: Option<f32>| {
                let r = rapport(t, f);
                let (s, verdict) = match seuil {
                    Some(s) if r >= s => (format!("{s:.1}:1"), "tenu".to_string()),
                    Some(s) => {
                        hors_seuil.push(format!("{etat} : {paire} ({r:.2}:1 < {s:.1}:1)"));
                        (format!("{s:.1}:1"), "**SOUS LE SEUIL**".to_string())
                    }
                    None => ("aucun".to_string(), "décor".to_string()),
                };
                let tc = D2D1_COLOR_F { a: 1.0, ..*t };
                let _ = writeln!(o, "| {paire} | {} (α {:.2}) | {} | {r:.2}:1 | {s} | {verdict} |", hex(&tc), t.a, hex(f));
            };
            for (nom_fond, sous) in &fonds {
                let textes = [("texte principal", BLANC, 4.5), ("texte secondaire", BLANC_DOUX, 4.5), ("texte tertiaire", BLANC_FAIBLE, 4.5), ("accent", ACCENT, 4.5), ("erreur", ERREUR, 4.5), ("indisponible", DESACTIVE, 3.0)];
                for (nom, jeton, seuil) in textes {
                    // Un survol, une sélection ou une carte ne s'applique pas à tout le texte : on garde toutes les paires, c'est le pire cas
                    ligne(&mut o, format!("{nom} sur {nom_fond}"), &vu(&jeton), sous, Some(seuil));
                }
            }
            let accent = D2D1_COLOR_F { a: 1.0, ..vu(&ACCENT) };
            ligne(&mut o, "encre sur aplat d'accent".to_string(), &vu(&ENCRE_SUR_ACCENT), &accent, Some(4.5));
            ligne(&mut o, "teinte « Nombre » (aperçu de code) sur fenêtre".to_string(), &vu(&TEINTE_NOMBRE), &fond, Some(4.5));
            let (texte_halo, fond_halo) = couleurs_sous_halo(clair, renforce);
            ligne(&mut o, "texte secondaire sous le halo du reflet (maximum)".to_string(), &texte_halo, &fond_halo, Some(4.5));
            ligne(&mut o, "anneau de focus clavier sur fenêtre".to_string(), &vu(&ANNEAU), &fond, Some(3.0));
            ligne(&mut o, "point d'accent de la ligne choisie sur fenêtre".to_string(), &vu(&ACCENT), &fond, Some(3.0));
            ligne(&mut o, "contour de vignette choisie sur fenêtre".to_string(), &vu(&BORDURE_SELECTION_GRILLE), &fond, None);
            ligne(&mut o, "Pixel, jour".to_string(), &vu(&PIXEL_JOUR), &fond, Some(3.0));
            for (c, nom) in crate::groupes::COULEURS {
                ligne(&mut o, format!("groupe {nom}"), &vu(&crate::rendu::Rendu::couleur_groupe(c)), &fond, Some(3.0));
            }
            use crate::outils::Balise;
            for (b, nom) in [(Balise::Rouge, "rouge"), (Balise::Blanc, "blanche"), (Balise::Gris, "grise")] {
                ligne(&mut o, format!("balise {nom}"), &vu(&crate::rendu::Rendu::couleur_balise(b)), &fond, Some(3.0));
            }
            for (nom, sombre, _) in GENRES {
                ligne(&mut o, format!("genre {nom}"), &vu(&sombre), &fond, Some(3.0));
            }
            ligne(&mut o, "filet (LIGNE) sur fenêtre".to_string(), &vu(&LIGNE), &fond, None);
            ligne(&mut o, "trait discret (BLANC_TRES_FAIBLE) sur fenêtre".to_string(), &vu(&BLANC_TRES_FAIBLE), &fond, None);
            ligne(&mut o, "trame de points sur fenêtre".to_string(), &vu(&POINT_TRAME), &fond, None);
            o.push('\n');
        }
        o.push_str("## Paires sous le seuil\n\n");
        if hors_seuil.is_empty() {
            o.push_str("Aucune.\n");
        } else {
            for h in &hors_seuil {
                let _ = writeln!(o, "- {h}");
            }
        }
        o
    }

    /// A3 : le fichier committé est exactement ce que le code mesure ; une couleur changée sans régénérer le document fait échouer le test.
    #[test]
    fn tableau_de_contraste_est_a_jour() {
        let attendu = generer_contraste();
        let chemin = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs").join("ui").join("contraste.md");
        if std::env::var_os("SPACEFILES_REGENERER_CONTRASTE").is_some() {
            std::fs::write(&chemin, &attendu).expect("écriture du tableau de contraste");
            return;
        }
        // Version publiée sur GitHub : docs/ui n'en fait pas partie, il n'y a rien à comparer
        if !chemin.parent().is_some_and(|d| d.exists()) {
            return;
        }
        let lu = std::fs::read_to_string(&chemin).unwrap_or_default().replace("\r\n", "\n");
        assert!(lu == attendu, "docs/ui/contraste.md ne correspond plus au code : le régénérer avec `$env:SPACEFILES_REGENERER_CONTRASTE=1; cargo test --release tableau_de_contraste`");
    }

    /// A3 : en thèmes sombre et clair ordinaires, aucune paire de texte ne passe sous son seuil (contraste renforcé : voir le document)
    #[test]
    fn aucune_paire_de_texte_sous_le_seuil_hors_renfort() {
        let doc = generer_contraste();
        let (debut, fin) = (doc.find("## SOMBRE\n").unwrap(), doc.find("## SOMBRE, CONTRASTE RENFORCÉ").unwrap());
        let ordinaires = &doc[debut..fin];
        let pires: Vec<&str> = ordinaires.lines().filter(|l| l.contains("SOUS LE SEUIL")).collect();
        assert!(pires.is_empty(), "paires sous le seuil : {pires:#?}");
    }

    /// Précédence : réglage local explicite > avis partagé > Windows > sombre
    #[test]
    fn precedence_du_theme() {
        use crate::eco::partage::Theme::{Dark, Light, System};
        for windows in [false, true] {
            // Réglage local explicite : bat l'avis partagé et Windows
            for avis in [None, Some(Dark), Some(Light), Some(System)] {
                assert!(!theme_effectif(ChoixTheme::Sombre, avis, windows));
                assert!(theme_effectif(ChoixTheme::Clair, avis, windows));
                assert_eq!(theme_effectif(ChoixTheme::Systeme, avis, windows), windows, "Systeme suit Windows, pas l'avis");
            }
            // Auto : l'avis partagé, `system` renvoie à Windows, rien : sombre
            assert!(theme_effectif(ChoixTheme::Auto, Some(Light), windows));
            assert!(!theme_effectif(ChoixTheme::Auto, Some(Dark), windows));
            assert_eq!(theme_effectif(ChoixTheme::Auto, Some(System), windows), windows);
            assert!(!theme_effectif(ChoixTheme::Auto, None, windows), "aucun avis : sombre, même si Windows est clair");
        }
    }

    #[test]
    fn choix_de_theme_depuis_le_fichier() {
        for c in ChoixTheme::TOUS {
            assert_eq!(ChoixTheme::depuis_cle(c.cle()), c);
        }
        assert_eq!(ChoixTheme::depuis_cle(" Clair "), ChoixTheme::Clair);
        assert_eq!(ChoixTheme::depuis_cle("violet"), ChoixTheme::Auto);
        assert_eq!(ChoixTheme::depuis_cle(""), ChoixTheme::Auto);
        assert_eq!(ChoixTheme::default(), ChoixTheme::Auto);
    }

    #[test]
    fn ressort_de_la_maquette() {
        assert_eq!(ressort(0.0), 0.0);
        assert_eq!(ressort(1.0), 1.0);
        assert!(ressort(0.5) > 1.0, "le ressort dépasse avant de se poser");
        assert!(ressort(0.1) < 1.0);
        assert_eq!(ressort(2.0), 1.0);
        assert_eq!(ressort(-1.0), 0.0);
    }

    #[test]
    fn courbe_css_ease() {
        assert_eq!((ease(0.0), ease(1.0), ease(-1.0), ease(3.0)), (0.0, 1.0, 0.0, 1.0));
        assert_eq!((ease_in(0.0), ease_in(1.0)), (0.0, 1.0));
        assert!(ease_in(0.25) < 0.2 && ease_in(0.75) > 0.55, "ease_in part lentement : {} {}", ease_in(0.25), ease_in(0.75));
        // `ease` monte vite au début, sans dépasser 1
        assert!(ease(0.25) > 0.35 && ease(0.5) < 1.0, "ease : {} {}", ease(0.25), ease(0.5));
        let mut avant = 0.0;
        for k in 0..=100 {
            let v = ease(k as f32 / 100.0);
            assert!(v >= avant - 1e-6, "ease monotone");
            avant = v;
        }
        // Le ressort est bien un cas de `bezier`
        assert_eq!(ressort(0.37), bezier(0.37, 0.2, 1.25, 0.3, 1.0));
    }

    #[test]
    fn accent_et_erreur_opaques_en_contraste_eleve() {
        // `contraste_avec` prend le drapeau en paramètre : aucun état global n'est touché
        assert_eq!(contraste_avec(&ACCENT, true).a, 1.0);
        assert_eq!(contraste_avec(&ERREUR, true).a, 1.0);
    }

    #[test]
    fn accents_translucides_lisibles_en_contraste_eleve() {
        // Palette simulée (thème « Contraste élevé n° 1 » : fond noir, texte blanc, lien jaune, choix cyan, texte du choix noir)
        let p = PaletteContraste { fenetre: rgba(0, 0, 0, 1.0), texte: rgba(255, 255, 255, 1.0), lien: rgba(255, 255, 0, 1.0), choix: rgba(0, 255, 255, 1.0), texte_choix: rgba(0, 0, 0, 1.0) };
        let meme = |a: &D2D1_COLOR_F, b: &D2D1_COLOR_F| identique(a, b);
        // Fond de ligne choisie : COLOR_HIGHLIGHT plein, jamais l'aplat COLOR_HOTLIGHT sous un texte
        assert!(meme(&contraste_avec_palette(&ACCENT_SELECTION, &p), &p.choix));
        assert!(!meme(&contraste_avec_palette(&ACCENT_SELECTION, &p), &p.lien));
        // Traits : COLOR_HOTLIGHT plein
        for trait_ in [ACCENT_BORD, BORDURE_SELECTION_GRILLE, ACCENT, ERREUR] {
            assert!(meme(&contraste_avec_palette(&trait_, &p), &p.lien));
        }
        // Voile du lasso (accent à 10 %) : COLOR_HIGHLIGHT, alpha conservé, sinon l'aplat masquerait les lignes
        let lasso = contraste_avec_palette(&D2D1_COLOR_F { a: 0.10, ..ACCENT }, &p);
        assert!(meme(&D2D1_COLOR_F { a: 1.0, ..lasso }, &p.choix) && lasso.a == 0.10);
        // Sélection de texte : COLOR_HIGHLIGHT, alpha conservé
        let vise = contraste_avec_palette(&ACCENT_VISE, &p);
        assert!(meme(&D2D1_COLOR_F { a: 1.0, ..vise }, &p.choix) && vise.a == ACCENT_VISE.a);
        // Le texte blanc devient COLOR_WINDOWTEXT, le voile COLOR_WINDOW
        assert!(meme(&contraste_avec_palette(&BLANC, &p), &p.texte));
        assert!(meme(&contraste_avec_palette(&VOILE, &p), &p.fenetre));
    }

    #[test]
    fn un_accent_anime_garde_sa_teinte_en_contraste_eleve() {
        let p = PaletteContraste { fenetre: rgba(0, 0, 0, 1.0), texte: rgba(255, 255, 255, 1.0), lien: rgba(255, 255, 0, 1.0), choix: rgba(0, 255, 255, 1.0), texte_choix: rgba(0, 0, 0, 1.0) };
        for role in [ACCENT, ERREUR] {
            // Tout alpha d'animation (0,25 à 1) : toujours COLOR_HOTLIGHT, jamais COLOR_HIGHLIGHT, et l'alpha est celui de l'animation
            for a in [0.1_f32, 0.25, 0.3, 0.55, 0.9, 1.0] {
                let c = contraste_anime_palette(&role, a, &p);
                assert!(identique(&D2D1_COLOR_F { a: 1.0, ..c }, &p.lien), "teinte stable pour alpha {a}");
                assert!((c.a - a).abs() < 1e-6, "alpha {a} -> {}", c.a);
            }
        }
    }

    #[test]
    fn echelle_des_rayons() {
        // Les rayons sont des multiples de 4, rangés du plus petit au plus grand
        assert!(RAYON_PETIT < RAYON_MOYEN && RAYON_MOYEN < RAYON_GRAND);
        for r in [RAYON_PETIT, RAYON_MOYEN, RAYON_GRAND] {
            assert_eq!(r % 4.0, 0.0, "rayon hors échelle : {r}");
        }
    }

    #[test]
    fn le_dessin_n_ecrit_aucun_rayon_hors_echelle() {
        // Tout `radiusX:` suivi d'un nombre doit être un trait fin (≤ 2) ; les coins passent par les jetons ou `rayon_pilule`
        let source = include_str!("rendu.rs");
        let mut fautes = Vec::new();
        for (n, ligne) in source.lines().enumerate() {
            let mut reste = ligne;
            while let Some(i) = reste.find("radiusX: ") {
                reste = &reste[i + "radiusX: ".len()..];
                let nombre: String = reste.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
                if let Ok(v) = nombre.parse::<f32>() {
                    if v > 2.0 {
                        fautes.push(format!("rendu.rs:{} radiusX: {nombre}", n + 1));
                    }
                }
            }
        }
        assert!(fautes.is_empty(), "rayons écrits en dur hors échelle : {fautes:?}");
    }

    /// S7-03 : le test ci-dessus ne voit ni un `if` ni une constante. Ici : aucun rayon conditionnel écrit en dur, et chaque
    /// constante `*_RAYON` littérale de `rendu.rs` est sur l'échelle (8 / 12 / 16), sauf l'exception documentée des touches
    /// de clavier (6 DIP sur 18 de haut : une touche n'est pas un bouton) ; la pastille est une pilule (rayon = demi-hauteur)
    #[test]
    fn rayons_conditionnels_et_constantes_sur_l_echelle() {
        let source = include_str!("rendu.rs");
        let mut fautes = Vec::new();
        for (n, ligne) in source.lines().enumerate() {
            let code = ligne.split("//").next().unwrap_or("");
            if code.contains("radiusX: if ") || code.contains("radiusY: if ") {
                fautes.push(format!("rendu.rs:{} rayon conditionnel écrit en dur", n + 1));
            }
            if let Some(i) = code.find("_RAYON: f32 = ") {
                let nom = code[..i].rsplit(' ').next().unwrap_or("");
                let nombre: String = code[i + "_RAYON: f32 = ".len()..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
                if let Ok(v) = nombre.parse::<f32>() {
                    let sur_echelle = [RAYON_PETIT, RAYON_MOYEN, RAYON_GRAND].contains(&v);
                    if !sur_echelle && nom != "TOUCHE" {
                        fautes.push(format!("rendu.rs:{} {nom}_RAYON = {v} hors échelle", n + 1));
                    }
                }
            }
        }
        assert!(fautes.is_empty(), "{fautes:?}");
        assert_eq!(crate::pastilles::RAYON, crate::pastilles::HAUTEUR / 2.0, "la pastille est une pilule");
    }

    /// S7-01 / S7-17 : en thème clair les 9 couleurs de genre prennent leur version foncée, l'alpha d'entrée est gardé, le
    /// sombre ne change pas d'un bit. Limite assumée : le contraste 3:1 (WCAG 1.4.11) est mesuré sur la teinte OPAQUE ; le
    /// dessin de la carte utilise des alphas de 0,30 à 0,85 (`rendu::couleur_genre`), dont le contraste réel est plus faible
    /// et n'est PAS garanti par ce test (il garantit la teinte, pas le rendu fondu)
    #[test]
    fn couleurs_de_genre_opaques_lisibles_en_clair() {
        let fond_clair = rgba(247, 247, 248, 1.0);
        let noir = rgba(0, 0, 0, 1.0);
        for (nom, sombre, clair) in &GENRES {
            let vu = transformer(sombre, true, false, false);
            assert!(meme(&vu, clair), "genre {nom} : la version claire n'est pas celle du jeton");
            let r = rapport(&vu, &fond_clair);
            assert!(r >= 3.0, "genre {nom} : {r:.2}:1 sur le fond clair < 3:1");
            let rs = rapport(sombre, &noir);
            assert!(rs >= 3.0, "genre {nom} : {rs:.2}:1 sur le noir < 3:1");
            assert!(meme(&transformer(sombre, false, false, false), sombre), "genre {nom} change en sombre");
            for a in [0.30, 0.40, 0.55, 0.85] {
                let fondu = D2D1_COLOR_F { a, ..*sombre };
                let v = transformer(&fondu, true, false, false);
                assert_eq!(v.a, a, "genre {nom} : alpha {a} perdu");
                assert!(meme(&D2D1_COLOR_F { a: 1.0, ..v }, clair));
            }
        }
        // Les 9 teintes sombres sont distinctes entre elles et des autres jetons (aucune collision dans `vers_clair`)
        for (i, (na, a, _)) in GENRES.iter().enumerate() {
            for (nb, b, _) in GENRES.iter().skip(i + 1) {
                assert!(!meme_teinte(a, b), "genres {na} et {nb} de même teinte");
            }
            for g in [GROUPE_VIOLET, GROUPE_BLEU, GROUPE_VERT, GROUPE_AMBRE, GRIS_GROUPE, TEINTE_NOMBRE, ACCENT, ERREUR] {
                assert!(!meme_teinte(a, &g), "genre {na} confondu avec un autre jeton");
            }
        }
    }

    /// S7-02 : les gris. `GRIS_GROUPE` (élément graphique : 3:1) dans les deux thèmes ; `BLANC_TRES_FAIBLE` reste un trait (plus
    /// faible que 3:1 par choix) mais ne porte jamais de texte : aucune ligne de `rendu.rs` ne l'envoie à `texte` ou `aide`
    #[test]
    fn gris_et_filets_tiennent_leur_role() {
        let (fond_clair, noir) = (rgba(247, 247, 248, 1.0), rgba(0, 0, 0, 1.0));
        for (theme, clair, fond) in [("sombre", false, noir), ("clair", true, fond_clair)] {
            let vu = transformer(&GRIS_GROUPE, clair, false, false);
            let r = rapport(&vu, &fond);
            assert!(r >= 3.0, "gris du groupe en {theme} : {r:.2}:1 < 3:1");
            // Le trait très faible reste visible comme trait (au-dessus de 1,2:1) ; sous 3:1, donc interdit au texte
            let t = rapport(&transformer(&BLANC_TRES_FAIBLE, clair, false, false), &fond);
            assert!((1.2..3.0).contains(&t), "BLANC_TRES_FAIBLE en {theme} : {t:.2}:1");
        }
        let source = include_str!("rendu.rs");
        let lignes: Vec<&str> = source.lines().collect();
        let mut fautes = Vec::new();
        for (i, l) in lignes.iter().enumerate() {
            if !l.contains("BLANC_TRES_FAIBLE") || l.trim_start().starts_with("//") {
                continue;
            }
            let suivante = lignes.get(i + 1).copied().unwrap_or("");
            if l.contains(".texte(") || l.contains(".aide(") || suivante.contains("self.texte(") || suivante.contains("self.aide(") {
                fautes.push(format!("rendu.rs:{}", i + 1));
            }
        }
        assert!(fautes.is_empty(), "BLANC_TRES_FAIBLE (trait) utilisé pour du texte : {fautes:?}");
    }

    /// S7-07 : Contraste élevé de Windows, palettes simulées (fond noir/texte blanc, puis fond blanc/texte noir) : l'encre, l'accent,
    /// l'erreur et le fond de segment de la page ESPACE deviennent la couleur de texte ou de sélection du système (rapport de
    /// luminance sur le fond du système ; le texte par défaut du terminal est testé dans `grille_terminal.rs`). Les teintes de
    /// genre et les couleurs ANSI des programmes ne sont pas recolorées : à contrôler à la main avec un vrai thème (non vu).
    #[test]
    fn contraste_eleve_garde_l_encre_lisible_sur_les_deux_palettes() {
        let noire = PaletteContraste { fenetre: rgba(0, 0, 0, 1.0), texte: rgba(255, 255, 255, 1.0), lien: rgba(255, 255, 0, 1.0), choix: rgba(0, 255, 255, 1.0), texte_choix: rgba(0, 0, 0, 1.0) };
        let blanche = PaletteContraste { fenetre: rgba(255, 255, 255, 1.0), texte: rgba(0, 0, 0, 1.0), lien: rgba(0, 0, 128, 1.0), choix: rgba(0, 128, 0, 1.0), texte_choix: rgba(255, 255, 255, 1.0) };
        for (nom_palette, p) in [("noire", noire), ("blanche", blanche)] {
            for (nom, jeton) in [("BLANC", BLANC), ("BLANC_DOUX", BLANC_DOUX), ("BLANC_FAIBLE", BLANC_FAIBLE), ("ACCENT", ACCENT), ("ERREUR", ERREUR)] {
                let vu = contraste_avec_palette(&jeton, &p);
                let r = rapport(&vu, &p.fenetre);
                assert!(r >= 4.5, "palette {nom_palette} : {nom} {r:.2}:1 sur COLOR_WINDOW < 4,5:1");
            }
            // Fond de segment actif (blanc 20 %) : une teinte du texte système, translucide, jamais le blanc d'origine
            let seg = contraste_avec_palette(&ESPACE_SEGMENT_ACTIF, &p);
            assert!(seg.a > 0.0 && identique(&D2D1_COLOR_F { a: 1.0, ..seg }, &p.texte), "palette {nom_palette} : segment actif {seg:?}");
        }
    }

    /// S7-04 : les tailles de texte sont des jetons rangés ; 13 et 13,5 restent distincts (écart voulu de la maquette) ; plus
    /// aucune taille littérale dans `construire_formats`
    #[test]
    fn tailles_de_texte_en_jetons() {
        let tailles = [TAILLE_CODE, TAILLE_PETIT, TAILLE_TEXTE, TAILLE_VOLET, TAILLE_LISTE, TAILLE_TITRE, TAILLE_APERCU_TITRE, TAILLE_PAGE, TAILLE_GRAND];
        assert!(tailles.windows(2).all(|w| w[0] < w[1]), "tailles non rangées : {tailles:?}");
        assert_eq!((TAILLE_TEXTE, TAILLE_VOLET), (13.0, 13.5));
        let source = include_str!("rendu.rs");
        let debut = source.find("fn construire_formats").expect("construire_formats");
        let fin = debut + source[debut..].find("\nimpl Rendu").expect("fin de construire_formats");
        let mut fautes = Vec::new();
        for (n, l) in source[debut..fin].lines().enumerate() {
            let code = l.split("//").next().unwrap_or("");
            for appel in ["format_sans(&dw, ", "format_texte(&dw, ", "format_mono(&dw, "] {
                if let Some(i) = code.find(appel) {
                    if code[i + appel.len()..].starts_with(|c: char| c.is_ascii_digit()) {
                        fautes.push(format!("construire_formats +{n} : {}", code.trim()));
                    }
                }
            }
            if code.contains("11.0 * crate::reglages") {
                fautes.push(format!("construire_formats +{n} : {}", code.trim()));
            }
        }
        assert!(fautes.is_empty(), "tailles de texte écrites en dur : {fautes:?}");
    }

    /// S7-06 : les voiles modaux et la carte de menu gardent leurs valeurs d'avant (aucun changement visuel) et `rendu.rs`
    /// n'écrit plus ces couleurs en dur
    #[test]
    fn jetons_de_voiles_et_cartes_sans_changement_visuel() {
        assert!(meme(&VOILE_MODAL_GALERIE, &rgba(0, 0, 0, 0.88)));
        assert!(meme(&VOILE_MODAL_PALETTE, &rgba(0, 0, 0, 0.45)));
        assert!(meme(&VOILE_MODAL_CONFLIT, &rgba(0, 0, 0, 0.6)));
        assert!(meme(&VOILE_MODAL_LOT, &rgba(0, 0, 0, 0.55)));
        assert!(meme(&CARTE_MENU, &rgba(16, 16, 16, 0.98)));
        assert!(meme(&GRIS_GROUPE, &rgba(140, 140, 140, 1.0)));
        assert!(meme(&ESPACE_SEGMENT_ACTIF, &rgba(255, 255, 255, 0.20)));
        assert!(meme(&ESPACE_SEGMENT_ACTIF_CLAIR, &rgba(16, 16, 20, 0.14)));
        // Les voiles restent noirs et translucides en clair (comme avant : `vers_clair` ne les touche pas)
        for v in [VOILE_MODAL_GALERIE, VOILE_MODAL_PALETTE, VOILE_MODAL_CONFLIT, VOILE_MODAL_LOT] {
            assert!(meme(&transformer(&v, true, false, false), &v));
        }
        assert!(meme(&transformer(&CARTE_MENU, true, false, false), &rgba(247, 247, 248, 0.98)));
        let source = include_str!("rendu.rs");
        for motif in ["rgba(0, 0, 0, 0.88)", "rgba(0, 0, 0, 0.45)", "rgba(0, 0, 0, 0.6", "rgba(0, 0, 0, 0.55)", "rgba(16, 16, 16,", "rgba(140, 140, 140"] {
            assert!(!source.contains(motif), "`{motif}` écrit en dur dans rendu.rs : passer par le jeton de theme.rs");
        }
    }

    /// Audit S7-10 : tout texte affiché en capitales porte ses accents (le jeu Doto et Segoe UI Variable les ont). Les
    /// mots sont coupés en deux morceaux pour que ce fichier ne se détecte pas lui-même.
    #[test]
    fn textes_en_capitales_sans_accent_manquant() {
        let mots: Vec<String> = [("APER", "CU"), ("ENTR", "EE"), ("ECH", "AP"), ("ELEM", "ENT"), ("ELEM", "ENTS"), ("REESS", "AYEZ"), ("DEPL", "IER"), ("TELECH", "ARGER"), ("RESUL", "TAT"), ("RESUL", "TATS"), ("REGL", "AGES"), ("ACC", "ES"), ("RETAB", "LI"), ("RETAB", "LIE"), ("RETAB", "LIT"), ("RETAB", "LISSEMENT"), ("RIEN ", "A FAIRE"), ("DÉJÀ ", "A"), ("RESTAUR", "EE"), ("TROU", "VE"), ("TROU", "VES"), ("COMPL", "ETER"), ("DEF", "ILER"), ("SIGN", "E PAR"), ("NON SIGN", "E")]
            .iter()
            .map(|(a, b)| format!("{a}{b}"))
            .collect();
        // « ACCES » et « ENTREE » sont aussi des identifiants dans le code : seuls les littéraux de chaînes comptent
        fn fichiers(dir: &std::path::Path, sortie: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    fichiers(&p, sortie);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    sortie.push(p);
                }
            }
        }
        let mut tous = Vec::new();
        fichiers(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut tous);
        let mut fautes = Vec::new();
        for p in tous {
            if p.file_name().is_some_and(|n| n == "archive.rs") {
                continue;
            }
            let texte = std::fs::read_to_string(&p).unwrap();
            for (n, ligne) in texte.lines().enumerate() {
                if ligne.trim_start().starts_with("//") {
                    continue;
                }
                let c: Vec<char> = ligne.chars().collect();
                let mut i = 0;
                while i < c.len() {
                    // Un `'"'` n'ouvre pas une chaîne
                    if c[i] == '\'' && i + 2 < c.len() && c[i + 2] == '\'' {
                        i += 3;
                        continue;
                    }
                    if c[i] != '"' {
                        i += 1;
                        continue;
                    }
                    let mut j = i + 1;
                    while j < c.len() && c[j] != '"' {
                        j += if c[j] == '\\' { 2 } else { 1 };
                    }
                    let corps: String = c[i + 1..j.min(c.len())].iter().collect();
                    for m in &mots {
                        let mut depart = 0;
                        while let Some(k) = corps[depart..].find(m.as_str()) {
                            let d = depart + k;
                            let f = d + m.len();
                            let avant = corps[..d].chars().next_back();
                            let apres = corps[f..].chars().next();
                            let colle = |x: Option<char>| x.is_some_and(|x| x.is_alphanumeric() || x == '_');
                            if !colle(avant) && !colle(apres) {
                                fautes.push(format!("{}:{} : « {m} » dans « {corps} »", p.display(), n + 1));
                            }
                            depart = f;
                        }
                    }
                    i = j + 1;
                }
            }
        }
        assert!(fautes.is_empty(), "capitales sans accent :\n{}", fautes.join("\n"));
    }

    /// Audit S7-05 : l'échelle d'espacement est croissante et les marges migrées gardent leur valeur
    #[test]
    fn echelle_d_espacement() {
        assert_eq!([ESPACE_4, ESPACE_8, ESPACE_12, ESPACE_16, ESPACE_24], [4.0, 8.0, 12.0, 16.0, 24.0]);
        assert_eq!((REGLAGES_MARGE, MARGE_LISTE), (24.0, 24.0));
    }
}
