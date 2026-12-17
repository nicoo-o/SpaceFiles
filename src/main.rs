// SpaceFiles : fenêtre principale (Win32 natif, sans bordure, fond noir opaque)
#![windows_subsystem = "windows"]
// clippy 1.99 réclame `const` sur des `thread_local!` qui le portent déjà (faux positif sous Windows)
#![allow(clippy::missing_const_for_thread_local)]
// Choix assumés (audit du 14/11, phase 5) : les fonctions de dessin Direct2D reçoivent le contexte, la
// géométrie et les couleurs en paramètres séparés plutôt qu'en structure à construire à chaque image ; les types
// de retour des API Win32 sont longs ; les variantes d'énumérations reprennent le vocabulaire de l'interface.
// Les boucles indexées de rendu.rs lisent deux tableaux parallèles (entrées et pastilles) : un itérateur
// zippé y serait moins lisible.
#![allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    clippy::enum_variant_names,
    clippy::needless_range_loop
)]

mod apercu;
mod app;
mod assistant;
mod atomique;
mod arbre;
mod accessibilite;
mod arbre_uia;
mod comparaison;
mod constat;
mod droits;
mod liens;
mod partages;
mod mtp;
mod ocr;
mod panneau;
mod rangement;
mod archive;
mod pages;
mod hote_apercu;
mod webvue;
mod barre;
mod carte_conversion;
mod visite;
mod ffmpeg;
mod winhttp_dll;
mod conflit;
mod coquille;
mod defaut;
mod documents;
mod impression_pdf;
mod dossier;
mod doublons;
mod eco;
mod etats;
mod edition;
mod gel;
mod diagnostic;
mod plantages;
mod glyph;
mod etiquettes;
mod marquage;
mod groupes;
mod journal;
mod journal_historique;
mod historique;
mod icones;
mod idees;
mod audio;
mod audio_dll;
mod images;
mod index;
mod lot;
mod media_ffmpeg;
mod menu;
mod mouvement;
mod mesure_defilement;
mod migration;
mod miseajour;
mod navigateur;
mod langage;
mod operations;
mod orphelins;
mod modeles;
mod suivi;
mod tableau;
mod outils;
mod page;
mod palette;
mod pastilles;
mod pixel;
mod profil;
#[cfg(test)]
mod table_raccourcis;
mod raccourci;
mod service_recherche;
mod reglages;
mod secours;
mod reflet;
mod rendu;
mod sftp;
mod sons;
mod stockages;
mod amovibles;
mod surveillance;
mod session_windows;
mod synchro;
mod corbeille;
mod glyphes;
mod telechargements;
mod systeme;
mod theme;
mod commandes;
mod fenetre;
mod minuteries;
mod espace;
mod terminal;
// Santé du PC, étape S0 : échantillonneur (CPU, mémoire, disque, réseau ; anneaux de 60 points), sans interface ni minuterie.
mod sante;
// Étape O4 (taille de l'exe) : un seul tri stable instancié pour les tris des chemins froids
mod tri;
// Étape O1 : chronomètre du démarrage, actif seulement sous `SPACEFILES_MESURE_DEMARRAGE`
mod chrono_demarrage;
// Étape O1 : pilote graphique chargé dans un fil pendant que la fenêtre se prépare (~200 ms de la première image)
mod prechauffage_gpu;

use std::ffi::c_void;
use std::sync::atomic::Ordering;

use windows::core::{w, Result, HSTRING};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{OleInitialize, RegisterDragDrop, RevokeDragDrop};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;

use apercu::{Apercu, Galerie, Image, Vignettes, WM_APERCU, WM_GALERIE, WM_VIGNETTE};
use app::{Affichage, App, Cible, Fini, Lecture, MessageFond, WM_AUDIO, WM_CONVERSION, WM_FOND, WM_GIT, WM_LECTURE, WM_OUTIL, WM_PALETTE_TACHE, WM_SAUVEGARDE};
use dossier::{Emplacement, Entree};
use edition::Edition;
use lot::Lot;
use outils::{Balise, Git};
use palette::{Commande, Palette};
use operations::{Bilan, WM_OPERATION_FINIE, WM_PROGRES};
use page::{Element, Formulaire, Page};
use reglages::{Depart, Stockage};
use rendu::{boutons_nav, case_grille, grille_x0, dedans, zone_essentiel_haut, zone_reglages_haut, zone_terminal, zone_terminal_grille, zones_onglets, zones_volet, dispo_volet, volet_defilable, Rendu, Vue, VuePage};
use stockages::Lieu;
use surveillance::WM_CHANGEMENT;
use theme::*;
use commandes::*;
use fenetre::*;
use minuteries::*;
use menu::Choix;

fn main() -> Result<()> {
    chrono_demarrage::demarrer();
    // QS1-c : les DLL se cherchent dans System32 (et les dossiers ajoutés par AddDllDirectory), plus dans le dossier de
    // l'exe ni dans le dossier courant : une DLL posée à côté d'un exe copié dans un dossier inscriptible ne se charge pas.
    // Premier appel du processus, y compris pour la branche élevée. Un échec est sans gravité (Windows ancien) : on continue.
    // SAFETY : appel sans pointeur, avant tout autre fil ; aucune DLL de l'application n'est chargée par nom court
    // (la seule, `uxtheme.dll`, est une DLL système).
    // Limite connue (N4, non essayée) : l'appel vaut pour tout le processus, y compris les extensions Shell tierces et pilotes que
    // Windows y charge (menu contextuel, IFileOperation, miniatures) : leurs dépendances privées, posées dans leur propre dossier, pourraient
    // ne plus se trouver (menu plus pauvre, extension absente). À tester avec l'exe installé et des extensions tierces ; si un symptôme
    // apparaît, retirer cet appel ou ajouter `LOAD_LIBRARY_SEARCH_DEFAULT_DIRS`.
    unsafe {
        let _ = windows::Win32::System::LibraryLoader::SetDefaultDllDirectories(
            windows::Win32::System::LibraryLoader::LOAD_LIBRARY_SEARCH_SYSTEM32 | windows::Win32::System::LibraryLoader::LOAD_LIBRARY_SEARCH_USER_DIRS,
        );
    }
    // ZR-03 : pas de boîte « Insérez un disque » pour tout le processus (le fil d'interface sonde aussi des chemins possiblement absents)
    dossier::sans_boite_disque_pour_le_processus();
    // Processus élevé lancé à la demande (E10) : une action d'une liste fermée, puis il sort. Avant tout le reste :
    // ni migration, ni journal, ni fenêtre dans un processus administrateur.
    // (`args_os` converti sans paniquer : un argument non Unicode ne doit pas fermer l'app ; un texte altéré échoue à la validation)
    if argument(1).as_deref() == Some("--admin") {
        std::process::exit(espace::admin::main_admin(argument(2).as_deref(), argument(3).as_deref(), argument(4).as_deref()));
    }
    // Avant tout accès aux réglages et au journal : le dossier SpaceFiles doit déjà contenir les anciennes données
    migration::migrer_profil();
    chrono_demarrage::reperer("migration");
    journal::installer();
    chrono_demarrage::reperer("journal");
    // Temporaires orphelins de plus d'une heure (fermeture brutale pendant une écriture), dans un fil
    atomique::nettoyer_au_demarrage();
    // Résident Win+E : pas de fenêtre, juste le raccourci
    if argument(1).as_deref() == Some("--resident") {
        // QC7-03 : le résident est lancé par la valeur Run ; si elle (ou un verbe de dossier) pointe vers un exe disparu, on la
        // repointe ici aussi, la fenêtre normale n'étant pas forcément lancée. Dans un fil : un chemin réseau mort bloquerait.
        std::thread::spawn(defaut::reparer_pointages);
        raccourci::resident();
        return Ok(());
    }
    // N52 : témoin posé avant toute lecture des réglages (`depart` les lit déjà)
    secours::commencer();
    let Some(depart) = depart() else {
        secours::abandonner();
        return Ok(());
    };
    chrono_demarrage::reperer("depart");
    // DPI avant tout autre fil : une superposition injectée dans le processus D3D (préchauffage ci-dessous) pourrait créer une
    // fenêtre ou fixer le contexte DPI avant nous, et l'appel échouerait en silence (fenêtre floue à 150 %). Relecture O1.
    // SAFETY : aucun pointeur, appel sans effet de bord hors du processus
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    // O1 : le pilote graphique se charge pendant la préparation de la fenêtre, pas au premier WM_PAINT
    prechauffage_gpu::lancer();
    // Les dossiers connus du Shell (favoris du volet) se lisent pendant que la fenêtre se crée : ~90 ms gagnés avant l'affichage
    systeme::precharger_favoris();
    // Une ligne par lancement : sans elle, un plantage avant la fenêtre ne dit pas quelle commande l'a provoqué (la sorte d'argument seulement : un chemin demandé par une autre application n'a rien à faire dans le journal)
    journal::ecrire(journal::Niveau::Info, "main", &format!("demarrage version {} argument : {}", env!("CARGO_PKG_VERSION"), sorte_d_arguments(&arguments(1))));
    std::thread::spawn(defaut::actualiser);
    let r = reglages::actuels();
    chrono_demarrage::reperer("reglages");
    // Onglets : ceux de la dernière fois (si demandé et ouvert sans dossier précis), sinon un seul
    let mut onglets: Vec<Emplacement> = Vec::new();
    // Marqueur laissé par une fenêtre qui n'a pas fermé proprement : les onglets reviennent même si le réglage est faux
    let restauration = faut_restaurer(r.restaurer_onglets, arret_precedent_anormal(), depart.is_some());
    let mut actif = 0;
    if restauration != Restauration::Rien {
        let rouverts: Vec<Option<Emplacement>> = r.onglets.iter().map(|s| depuis_session(s)).collect();
        actif = rang_apres_filtre(&rouverts.iter().map(Option::is_some).collect::<Vec<_>>(), r.onglet_actif);
        onglets = rouverts.into_iter().flatten().collect();
    }
    let apres_plantage = restauration == Restauration::ApresPlantage && !onglets.is_empty();
    if apres_plantage {
        journal::ecrire(journal::Niveau::Avert, "session", &format!("session restauree apres une fermeture anormale ({} onglets)", onglets.len()));
    }
    let actif = if onglets.is_empty() { 0 } else { actif.min(onglets.len() - 1) };
    if onglets.is_empty() {
        onglets.push(depart.unwrap_or_else(|| depart_reglage(&r)));
    }
    let affiche = onglets.remove(actif);

    unsafe {
        // OLE : glisser-déposer, presse-papiers et menus du Shell
        OleInitialize(None)?;
        chrono_demarrage::reperer("ole");
        // Thème effectif calculé une fois ici (réglages déjà lus plus haut), avant les menus et la fenêtre
        theme::recalculer();
        coquille::menus_theme(theme::clair());
        chrono_demarrage::reperer("theme_menus");
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();

        let classe = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: icone(GetSystemMetrics(SM_CXICON)),
            lpszClassName: w!("SpaceFiles"),
            ..Default::default()
        };
        RegisterClassW(&classe);
        chrono_demarrage::reperer("classe");

        let mut premier = App::sans_favoris(affiche);
        if apres_plantage {
            premier.annoncer("SESSION RESTAURÉE APRÈS UNE FERMETURE ANORMALE", false);
        }
        // Dit aussi aux lecteurs d'écran ; la barre d'état le garde ensuite
        if secours::actif() {
            premier.annoncer(secours::TEXTE, true);
        }
        // Une copie coupée en pleine écriture par la session précédente laisse un fichier à la bonne taille mais incomplet (QRC1-a)
        if let Some(alerte) = operations::copies_interrompues() {
            premier.annoncer(alerte, true);
        }
        // Un renommage en lot coupé entre ses deux temps laisse des fichiers sous un nom provisoire caché (QFN3-a)
        if let Some(alerte) = lot::lots_interrompus() {
            premier.annoncer(alerte, true);
        }
        if let Some((_, Some(nom))) = argument(1).and_then(|a| dossier::emplacement_depuis_url(a.trim().trim_matches('"'))) {
            premier.a_reselectionner = vec![nom];
        }
        // `--montrer` / `--ouvrir` : l'élément à choisir dans le dossier ouvert (résolu une seule fois, voir `ouverture_demandee`)
        if let Some((_, Some(nom))) = ouverture_demandee() {
            premier.a_reselectionner = vec![nom];
        }
        chrono_demarrage::reperer("app");
        let etat = Box::new(Fenetre {
            rendu: Rendu::nouveau()?,
            app: premier,
            fond: onglets.into_iter().map(App::sans_favoris).collect(),
            rang: actif,
            dpi: 96.0,
            suivi_souris: false,
            anime: false,
            apercu_visible: r.apercu,
            apercu: None,
            apercu_demande: None,
            apercu_numero: 0,
            apercu_attente: None,
            apercu_demande_le: None,
            suivi: None,
            terminaux: Vec::new(),
            terminal_actif: 0,
            terminal_dossier_liste: None,
            terminal_journal: false,
            terminal_operations: Vec::new(),
            terminal_operations_version: usize::MAX,
            historique_terminal: Default::default(),
            historique_terminal_charge: false,
            terminal_session_proposee: false,
            terminal_ecartes: 0,
            terminal_focus: false,
            simple_attend: false,
            epingle_posee: None,
            terminal_glisse: false,
            terminal_glisse_appli: false,
            terminal_molette_reste: 0.0,
            par_defaut: defaut::est_actif(),
            page: Page::nouvelle(),
            espace: espace::Etat::nouveau(),
            detectes: Vec::new(),
            etats: Default::default(),
            etats_en_cours: false,
            etats_mesure: None,
            win_e: defaut::win_e_actif(),
            second: None,
            second_sortant: None,
            focus_droite: false,
            focus_clavier: false,
            palette: None,
            historique: false,
            historique_defilement: 0.0,
            lot: None,
        carte_conv: None,
            visite: None,
            galerie: None,
            galerie_numero: 0,
            galerie_glisse: None,
            avaler_caractere: false,
            menu: None,
            avaler_clic: false,
            applications: Vec::new(),
            depot_droit: None,
            droit_depart: None,
            vignettes: None,
            annonce_armee: false,
            fermes: Vec::new(),
            session_vue: None,
            session_armee: false,
            active: false,
            reduite: false,
            clignement_arme: false,
            sante_armee: false,
            regard_voulu: (0.0, 0.0),
            image_yeux: 0,
            pixel_dans_palette: false,
            relais_depuis: None,
            plisse_depuis: None,
            pastille_fixee: None,
            pastille_masquee: false,
            activite_armee: false,
            pointeur: None,
            survol_appui: false,
            mesure_reflet_faite: false,
            reflet_actif: true,
            ouverture_attend: reglages::animations_actives(),
            ouverture: None,
            fermeture: None,
            mesure_ouverture: None,
            cadence: mouvement::Cadence::nouveau(),
            metronome: None,
        });

        // Propriété de l'état : prise par la procédure à WM_NCCREATE (puis libérée à WM_DESTROY). Si la création échoue avant,
        // personne ne la reprend : on la libère ici (S2-14). Après WM_NCCREATE, c'est WM_DESTROY qui s'en charge.
        chrono_demarrage::reperer("etat_fenetre");
        let brut = Box::into_raw(etat);
        crate::fenetre::ETAT_REPRIS.store(false, Ordering::SeqCst);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("SpaceFiles"),
            w!("SpaceFiles"),
            // Sans WS_SYSMENU : DWM ne dessine pas ses boutons par-dessus les nôtres,
            // tout en gardant Snap, l'ombre et les animations de réduction
            WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1200,
            760,
            None,
            None,
            instance,
            Some(brut as *const c_void),
        );
        let hwnd = match hwnd {
            Ok(h) => h,
            Err(e) => {
                if !crate::fenetre::ETAT_REPRIS.load(Ordering::SeqCst) {
                    // SAFETY: `brut` vient de `Box::into_raw` ci-dessus et la procédure ne l'a pas repris (WM_NCCREATE jamais reçu)
                    drop(Box::from_raw(brut));
                }
                return Err(e);
            }
        };
        chrono_demarrage::reperer("creation_fenetre");
        // Fenêtre principale ouverte : jusqu'à sa fermeture normale, un redémarrage la considère comme interrompue
        poser_marqueur();
        let petite = icone(GetSystemMetrics(SM_CXSMICON));
        SendMessageW(hwnd, WM_SETICON, WPARAM(ICON_SMALL as usize), LPARAM(petite.0 as isize));
        // Grande icône nette pour la barre des tâches et Alt+Tab (fond transparent)
        let grande = icone(GetSystemMetrics(SM_CXICON) * 2);
        SendMessageW(hwnd, WM_SETICON, WPARAM(ICON_BIG as usize), LPARAM(grande.0 as isize));
        chrono_demarrage::reperer("icones");

        // La lecture du premier dossier démarre pendant que la fenêtre s'affiche
        if let Some(f) = etat_de(hwnd) {
            f.rafraichir_lieux();
            for a in f.tous() {
                a.charger(hwnd);
            }
            f.app.charger_disques(hwnd);
        }
        chrono_demarrage::reperer("lectures_lancees");
        amovibles::inscrire(hwnd);
        chrono_demarrage::reperer("amovibles");
        // Verrouillage, déconnexion et Bureau à distance (QC6-02, QC6-03) ; retiré à WM_DESTROY
        session_windows::inscrire(hwnd);
        chrono_demarrage::reperer("session_windows");
        let depot = coquille::Depot::nouveau(
            hwnd,
            coquille::Rappels { destination: depot_destination, survol: depot_survol, deposer: depot_deposer, deposer_droit: depot_menu },
        );
        let _ = RegisterDragDrop(hwnd, &depot);
        chrono_demarrage::reperer("abonnements");

        // Taille initiale adaptée à l'échelle de l'écran
        let dpi = dpi_de(hwnd) as i32;
        // Jamais plus grande que la zone de travail : à 200 % de DPI sur un petit écran, 1200 × 760 DIP déborderaient
        let mut zone = RECT::default();
        let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut zone as *mut RECT as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
        let (l, h) = (1440 * dpi / 96, 900 * dpi / 96);
        let (l, h) = if zone.right > zone.left { (l.min((zone.right - zone.left) * 9 / 10), h.min((zone.bottom - zone.top) * 9 / 10)) } else { (l, h) };
        let _ = SetWindowPos(hwnd, None, 0, 0, l, h, SWP_NOMOVE | SWP_NOZORDER);

        // Cadre DWM : coins arrondis et ombre native, client noir opaque (plus d'acrylique)
        let coins = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &coins as *const _ as *const c_void, 4);
        let fond = DWMSBT_NONE;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, &fond as *const _ as *const c_void, 4);
        // Mode sombre immersif, couleurs de la barre et de la bordure : selon le thème (changent à chaud, voir `rafraichir_apparence`)
        appliquer_dwm(hwnd, theme::clair());
        theme::a_appliquer();
        let _ = DwmExtendFrameIntoClientArea(hwnd, &MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 });
        // Le cadre DWM tient au style posé à la création ; une fois l'état DWM établi, on retire SYSMENU pour que
        // Windows ne dessine plus ses boutons (le mod nothing-boutons y superpose des points fantômes)
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        SetWindowLongPtrW(hwnd, GWL_STYLE, style & !(WS_SYSMENU.0 as isize));
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        chrono_demarrage::reperer("dwm");

        // Favoris du volet : la lecture lancée au début de `main` est finie (ou on l'attend ici), avant le premier dessin
        if let Some(f) = etat_de(hwnd) {
            for a in f.tous() {
                a.charger_favoris();
            }
        }
        chrono_demarrage::reperer("favoris");
        let _ = ShowWindow(hwnd, SW_SHOW);
        chrono_demarrage::reperer("showwindow");
        secours::surveiller();
        // Ouverture animée (lot 12A) : la minuterie d'animation porte les 560 ms et s'arrête d'elle-même ; coupée en mouvement réduit
        if let Some(f) = etat_de(hwnd) {
            if f.ouverture_attend {
                animer(hwnd, f);
            }
        }
        // F2 : visite guidée d'un profil neuf, notée vue dès qu'elle s'affiche (elle ne revient pas, même fermée en route). Le
        // résident a quitté `main` bien avant : il n'a pas de fenêtre à qui la montrer.
        if let Some(f) = etat_de(hwnd) {
            if visite::a_montrer(r.visite_vue, reglages::lecture_illisible() || secours::actif()) {
                f.visite = Some(Default::default());
                reglages::modifier(|r| r.visite_vue = true);
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        // `--terminal` : le panneau s'ouvre dans le dossier affiché (pour les captures, sans clic)
        if terminal_demande() {
            if let Some(f) = etat_de(hwnd) {
                basculer_terminal(hwnd, f);
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
        // Mode essai (bench santé) : `SPACEFILES_OUVRIR_ESPACE=vue[,ferme=S]` ouvre la Vue d'ensemble sans entrée
        minuteries::essai_ouvrir_espace(hwnd);
        // Déclencheurs du nettoyage (S4) : minuterie lente si l'un est activé ; « ouverture de session » : première ouverture après le démarrage du PC
        minuteries::regler_declencheurs(hwnd);
        minuteries::demarrage_declencheurs(hwnd);
        // Téléchargements du navigateur : un seul abonnement au dossier Téléchargements pour tout le processus (si le réglage le veut)
        // Analyse automatique de l'espace récupérable (E4c) : en fond, seulement si la dernière a plus de 24 h.
        // N52 : ni l'un ni l'autre en secours (les valeurs par défaut pourraient contredire ce que l'utilisateur a coupé)
        if !secours::actif() {
            navigateur::regler(hwnd);
            espace::instantane::lancer_si_ancienne();
        }
        // QS1-a : empreinte de référence de l'exe pour l'élévation, prise en fond (après la première image : jamais sur le chemin chaud)
        let _ = std::thread::Builder::new().name("empreinte-exe".into()).spawn(|| {
            let _ = espace::admin::memoriser_empreinte_de_reference();
        });
        // Formats audio écrits par ce PC : interrogation de Media Foundation (80 à 110 ms) en fond, le menu et la palette lisent le résultat
        let _ = std::thread::Builder::new().name("codecs-audio".into()).spawn(|| {
            audio::detecter();
        });
        // Restes d'un téléchargement de ffmpeg coupé net (archive partielle, exe sans témoin)
        ffmpeg::nettoyer_restes_en_fond();

        // QP5-a (b) : fil de garde qui écrit au journal si la boucle de messages ne répond plus pendant 10 s ; arrêté à la sortie
        let _garde = gel::Garde::demarrer(hwnd.0 as isize);
        chrono_demarrage::reperer("boucle");
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).into() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        // Une conversion audio en cours meurt avec le processus : annulée et attendue pour que son fichier partiel soit supprimé
        audio::arreter_et_attendre();
        // Même règle pour un téléchargement de ffmpeg en cours : rien de partiel ne doit rester
        ffmpeg::arreter_et_attendre();
        // L'historique s'écrit dans un fil : ne pas perdre la dernière action à la fermeture (ZR-11)
        journal_historique::attendre_ecriture();
        Ok(())
    }
}

/// R52 : garde-fous du démarrage (processus → fenêtre visible : 514 ms à chaud pour un budget de 400 ms, voir `AUDIT.md`). Aucun chronomètre :
/// une mesure de temps dans `cargo test` serait instable. Ce que ces tests tiennent, c'est la STRUCTURE qui rendait le démarrage rapide : ce
/// qui est lourd ne part pas avant la première image, et ce qui peut se faire en parallèle part avant la fenêtre. La mesure elle-même reste
/// `tools/bench/lancement.ps1`.
#[cfg(test)]
mod tests_demarrage {
    /// Le texte de `main()` : de `fn main` à la fin de la boucle de messages
    fn texte_de_main() -> &'static str {
        let source: &'static str = include_str!("main.rs");
        let debut = source.find("fn main() -> Result<()>").expect("fn main");
        let fin = source[debut..].find("while GetMessageW").expect("boucle de messages") + debut;
        &source[debut..fin]
    }

    /// Ce qui précède le premier affichage de la fenêtre (`ShowWindow`)
    fn avant_premiere_image() -> &'static str {
        let m = texte_de_main();
        &m[..m.find("ShowWindow(hwnd, SW_SHOW)").expect("ShowWindow")]
    }

    #[test]
    fn r52_rien_de_lourd_ne_part_avant_la_premiere_image() {
        let avant = avant_premiere_image();
        // Index de recherche, OCR, WebView2, terminal, analyse de l'espace : chacun démarre à la demande ou après l'affichage
        for lourd in ["index::demarrer", "index::reconstruire", "ocr::", "webvue::", "hote_apercu::", "Session::lancer", "instantane::lancer", "service_recherche::", "audio::detecter"] {
            assert!(!avant.contains(lourd), "`{lourd}` part avant la première image : R52 (démarrage) régresse");
        }
        // Le panneau terminal ne s'ouvre qu'à la demande (`--terminal`, après l'affichage)
        assert!(!avant.contains("basculer_terminal"), "le terminal s'ouvre avant la première image");
    }

    #[test]
    fn r52_les_favoris_se_lisent_pendant_que_la_fenetre_se_cree() {
        let m = texte_de_main();
        let precharge = m.find("systeme::precharger_favoris()").expect("préchargement des favoris");
        let creation = m.find("CreateWindowExW(").expect("création de la fenêtre");
        let attente = m.find("a.charger_favoris()").expect("attente des favoris");
        let affichage = m.find("ShowWindow(hwnd, SW_SHOW)").expect("affichage");
        // ~90 ms gagnés : la lecture part avant la fenêtre, on ne l'attend qu'au dernier moment avant le premier dessin
        assert!(precharge < creation, "les favoris doivent se lire pendant la création de la fenêtre");
        assert!(creation < attente && attente < affichage, "l'attente des favoris se fait juste avant l'affichage");
    }

    #[test]
    fn o1_le_pilote_graphique_se_charge_avant_la_fenetre() {
        let m = texte_de_main();
        let prechauffage = m.find("prechauffage_gpu::lancer()").expect("préchauffage du pilote graphique");
        let creation = m.find("CreateWindowExW(").expect("création de la fenêtre");
        let reglages = m.find("reglages::actuels()").expect("lecture des réglages");
        // ~200 ms (cible Direct2D du premier WM_PAINT) : le fil doit partir avant tout le travail du fil d'interface
        assert!(prechauffage < reglages && prechauffage < creation, "le préchauffage du pilote graphique doit partir au début de `main`");
        let rendu = include_str!("rendu.rs");
        assert!(rendu.contains("prechauffage_gpu::liberer()"), "le périphérique de préchauffage doit être libéré à la première image");
    }

    #[test]
    fn r52_la_lecture_du_premier_dossier_part_pendant_que_la_fenetre_s_affiche() {
        let m = texte_de_main();
        let lecture = m.find("a.charger(hwnd)").expect("lecture du premier dossier");
        let affichage = m.find("ShowWindow(hwnd, SW_SHOW)").expect("affichage");
        let depart_dwm = m.find("DwmExtendFrameIntoClientArea").expect("cadre DWM");
        // La lecture est lancée en fond avant l'habillage DWM et l'affichage : elle les chevauche au lieu de les suivre
        assert!(lecture < depart_dwm && lecture < affichage, "la lecture du premier dossier doit chevaucher l'habillage de la fenêtre");
    }

    #[test]
    fn r52_les_lectures_d_arriere_plan_ne_bloquent_pas_la_boucle_de_demarrage() {
        let m = texte_de_main();
        // Journal, nettoyage des temporaires, état par défaut : chacun dans un fil, jamais en ligne avant la fenêtre
        assert!(m.contains("std::thread::spawn(defaut::actualiser)"), "la lecture de l'état « navigateur par défaut » doit rester dans un fil");
        assert!(m.contains("atomique::nettoyer_au_demarrage()"));
        assert!(m.contains("espace::instantane::lancer_si_ancienne()"), "l'analyse automatique reste conditionnelle et en fond");
        // …et après l'affichage
        let affichage = m.find("ShowWindow(hwnd, SW_SHOW)").expect("affichage");
        assert!(m.find("lancer_si_ancienne").expect("analyse") > affichage, "l'analyse de l'espace ne part qu'après l'affichage");
    }
}
