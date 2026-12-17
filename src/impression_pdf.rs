// Texte, Markdown et HTML vers PDF (étape 17, C6, lot B). Le texte et le Markdown deviennent ici une page HTML dont tout le
// contenu est échappé ; l'impression se fait par `ICoreWebView2_7::PrintToPdf`, sur un fil à part (appartement mono-fil et
// pompe de messages, exigés par WebView2), dans une fenêtre hôte jamais montrée. La page n'est jamais ouverte par `file:` :
// elle est servie par nous sous un hôte fictif, depuis son seul dossier et ses sous-dossiers, sans cadre, objet, script ni
// requête réseau (un HTML hostile ne doit pas pouvoir imprimer un fichier d'ailleurs sur le PC). Le fichier (réservation du nom, temporaire, renommage) reste à `documents.rs`.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    take_pwstr, CoreWebView2EnvironmentOptions, CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    CallDevToolsProtocolMethodCompletedHandler, DOMContentLoadedEventHandler, DevToolsProtocolEventReceivedEventHandler, DownloadStartingEventHandler,
    NavigationCompletedEventHandler, NavigationStartingEventHandler, NewWindowRequestedEventHandler, PrintToPdfCompletedHandler,
    WebResourceRequestedEventHandler,
};
use windows::core::{w, Interface, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{BOOL, HWND};
use windows::Win32::System::WinRT::EventRegistrationToken;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, MsgWaitForMultipleObjects, PeekMessageW, TranslateMessage, MSG, PM_REMOVE, QS_ALLINPUT,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};

/// Temps laissé à une impression entière (démarrage du moteur, chargement, écriture)
pub const DELAI: Duration = Duration::from_secs(90);

/// Une page dont le texte est lu mais qui n'annonce jamais la fin de son chargement (feuille de style et `<object>` refusés
/// ensemble, constaté) est imprimée telle quelle après ce délai
const SURSIS: Duration = Duration::from_secs(10);

/// Après une annulation ou le délai, temps laissé au moteur pour lâcher le PDF avant de le fermer
const RAPPEL_APRES_ABANDON: Duration = Duration::from_secs(5);

/// Hôte fictif (« .invalid » n'existe jamais) sous lequel la page et ses voisins sont servis
const HOTE: &str = "https://page.spacefiles.invalid/";
/// Posée par nous sur la page : ni script, ni cadre, ni objet, ni ressource hors de l'hôte fictif (donc aucun `file:`)
const CSP: &str = "default-src 'none'; frame-src 'none'; object-src 'none'; img-src 'self' data:; style-src 'self' 'unsafe-inline' data:; font-src 'self' data:; base-uri 'none'; form-action 'none'";
/// Une ressource voisine, et toutes ensemble
const RESSOURCE_MAX: u64 = 50 << 20;
const RESSOURCES_MAX: u64 = 200 << 20;

const TROP_LONG: &str = "IMPRESSION TROP LONGUE · RÉDUISEZ LE DOCUMENT PUIS RÉESSAYEZ";
const ECHEC: &str = "IMPRESSION EN PDF IMPOSSIBLE · RÉESSAYEZ";
const ABSENT: &str = "WEBVIEW2 ABSENT · INSTALLEZ LE RUNTIME MICROSOFT EDGE WEBVIEW2";
const ANCIEN: &str = "WEBVIEW2 TROP ANCIEN POUR LE PDF · METTEZ À JOUR LE RUNTIME MICROSOFT EDGE WEBVIEW2";

// ───────────────────────── HTML fabriqué ─────────────────────────

/// Profondeur des citations et des mises en forme imbriquées : au-delà, le texte reste tel quel (pas de pile qui déborde)
const PROFONDEUR_MAX: u32 = 8;

fn echapper_dans(s: impl IntoIterator<Item = char>, o: &mut String) {
    for c in s {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c => o.push(c),
        }
    }
}

/// La page complète autour d'un corps déjà échappé. La règle CSP double les coupures du moteur : rien ne se charge
fn page(titre: &str, corps: &str) -> String {
    let mut o = String::with_capacity(corps.len() + 1024);
    o.push_str("<!doctype html>\n<html lang=\"fr\"><head><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\"><title>");
    echapper_dans(titre.chars(), &mut o);
    o.push_str(
        "</title><style>\
body{font:11pt/1.45 \"Segoe UI\",sans-serif;margin:0;color:#000;background:#fff;overflow-wrap:anywhere}\
pre,code{font-family:Consolas,monospace;font-size:10pt}\
pre{white-space:pre-wrap;background:#f4f4f4;padding:8px}\
pre.texte{background:none;padding:0;margin:0}\
blockquote{border-left:3px solid #999;margin-left:0;padding-left:12px;color:#444}\
h1,h2,h3,h4,h5,h6{line-height:1.2;break-after:avoid}\
</style></head><body>\n",
    );
    o.push_str(corps);
    o.push_str("</body></html>\n");
    o
}

/// Fichier texte : tel quel, les longues lignes repliées
pub fn page_texte(titre: &str, texte: &str) -> String {
    // Le premier saut de ligne après `<pre>` est avalé par le lecteur HTML : on en donne un à avaler
    let mut corps = String::from("<pre class=\"texte\">\n");
    echapper_dans(texte.chars(), &mut corps);
    corps.push_str("</pre>\n");
    page(titre, &corps)
}

/// Markdown simple : titres, listes, gras, italique, code, blocs de code, citations et liens. Le HTML écrit dans le
/// Markdown s'affiche comme du texte
pub fn page_markdown(titre: &str, texte: &str) -> String {
    let lignes: Vec<&str> = texte.lines().collect();
    let mut corps = String::new();
    blocs(&lignes, 0, &mut corps);
    page(titre, &corps)
}

/// Espaces en tête (une tabulation en vaut quatre)
fn retrait(l: &str) -> usize {
    l.chars().take_while(|c| *c == ' ' || *c == '\t').map(|c| if c == '\t' { 4 } else { 1 }).sum()
}

/// « ``` » ou « ~~~ » : (caractère, longueur)
fn cloture(l: &str) -> Option<(char, usize)> {
    let t = l.trim_start();
    let c = t.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let n = t.chars().take_while(|x| *x == c).count();
    (n >= 3).then_some((c, n))
}

fn titre_de(l: &str) -> Option<(usize, &str)> {
    let t = l.trim_start();
    let n = t.chars().take_while(|c| *c == '#').count();
    if retrait(l) > 3 || !(1..=6).contains(&n) {
        return None;
    }
    let reste = &t[n..];
    (reste.is_empty() || reste.starts_with([' ', '\t'])).then(|| (n, reste.trim().trim_end_matches('#').trim_end()))
}

/// Puce ou numéro : (liste numérotée, premier numéro, texte de l'élément)
fn element(l: &str) -> Option<(bool, u32, &str)> {
    let t = l.trim_start();
    if let Some(r) = t.strip_prefix(['-', '*', '+']) {
        return r.starts_with([' ', '\t']).then(|| (false, 1, r.trim_start()));
    }
    let n = t.bytes().take_while(u8::is_ascii_digit).count();
    if !(1..=9).contains(&n) {
        return None;
    }
    let r = t[n..].strip_prefix(['.', ')'])?;
    r.starts_with([' ', '\t']).then(|| (true, t[..n].parse().unwrap_or(1), r.trim_start()))
}

fn trait_horizontal(l: &str) -> bool {
    let signes: Vec<char> = l.chars().filter(|c| !c.is_whitespace()).collect();
    signes.len() >= 3 && matches!(signes[0], '-' | '*' | '_') && signes.iter().all(|c| *c == signes[0])
}

fn commence_un_bloc(l: &str) -> bool {
    l.trim().is_empty() || cloture(l).is_some() || titre_de(l).is_some() || element(l).is_some() || trait_horizontal(l) || l.trim_start().starts_with('>')
}

fn blocs(lignes: &[&str], profondeur: u32, o: &mut String) {
    let mut i = 0;
    while i < lignes.len() {
        let l = lignes[i];
        if l.trim().is_empty() {
            i += 1;
        } else if let Some((c, n)) = cloture(l) {
            i += 1;
            o.push_str("<pre><code>\n");
            while i < lignes.len() {
                let fin = lignes[i].trim();
                i += 1;
                if fin.len() >= n && fin.chars().all(|x| x == c) {
                    break;
                }
                echapper_dans(lignes[i - 1].chars(), o);
                o.push('\n');
            }
            o.push_str("</code></pre>\n");
        } else if retrait(l) >= 4 && element(l).is_none() {
            o.push_str("<pre><code>\n");
            while i < lignes.len() && (retrait(lignes[i]) >= 4 || lignes[i].trim().is_empty()) {
                let s = lignes[i];
                echapper_dans(s.strip_prefix("    ").or_else(|| s.strip_prefix('\t')).unwrap_or(s).chars(), o);
                o.push('\n');
                i += 1;
            }
            o.push_str("</code></pre>\n");
        } else if let Some((n, t)) = titre_de(l) {
            o.push_str(&format!("<h{n}>"));
            en_ligne(t, o);
            o.push_str(&format!("</h{n}>\n"));
            i += 1;
        } else if trait_horizontal(l) {
            o.push_str("<hr>\n");
            i += 1;
        } else if l.trim_start().starts_with('>') && profondeur < PROFONDEUR_MAX {
            let mut dedans = Vec::new();
            while i < lignes.len() {
                let Some(r) = lignes[i].trim_start().strip_prefix('>') else { break };
                dedans.push(r.strip_prefix(' ').unwrap_or(r));
                i += 1;
            }
            o.push_str("<blockquote>\n");
            blocs(&dedans, profondeur + 1, o);
            o.push_str("</blockquote>\n");
        } else if element(l).is_some() {
            i += liste(&lignes[i..], o);
        } else {
            let mut p = vec![l];
            i += 1;
            while i < lignes.len() && !commence_un_bloc(lignes[i]) {
                p.push(lignes[i]);
                i += 1;
            }
            o.push_str("<p>");
            let mut texte = String::new();
            for (k, s) in p.iter().enumerate() {
                if k > 0 {
                    // Deux espaces en fin de ligne : retour à la ligne (marqué par U+0001, que `en_ligne` traduit)
                    texte.push(if p[k - 1].ends_with("  ") { '\u{1}' } else { '\n' });
                }
                texte.push_str(s.trim());
            }
            en_ligne(&texte, o);
            o.push_str("</p>\n");
        }
    }
}

/// Une liste et ses sous-listes ; rend le nombre de lignes lues
fn liste(lignes: &[&str], o: &mut String) -> usize {
    // (retrait, numérotée) de chaque liste ouverte
    let mut ouvertes: Vec<(usize, bool)> = Vec::new();
    let mut texte = String::new();
    let fermer = |o: &mut String, numerotee: bool| o.push_str(if numerotee { "</li>\n</ol>\n" } else { "</li>\n</ul>\n" });
    let vider = |texte: &mut String, o: &mut String| {
        en_ligne(texte, o);
        texte.clear();
    };
    let mut i = 0;
    while i < lignes.len() {
        let l = lignes[i];
        if let Some((numerotee, numero, t)) = element(l).filter(|_| !trait_horizontal(l)) {
            vider(&mut texte, o);
            let r = retrait(l);
            while ouvertes.len() > 1 && ouvertes.last().is_some_and(|d| r < d.0) {
                if let Some((_, n)) = ouvertes.pop() {
                    fermer(o, n);
                }
            }
            let dernier = ouvertes.last().copied();
            let ouvrir = match dernier {
                None => true,
                Some((d, _)) if r >= d + 2 && ouvertes.len() < PROFONDEUR_MAX as usize => true,
                Some((_, n)) if n != numerotee => {
                    ouvertes.pop();
                    fermer(o, n);
                    true
                }
                Some(_) => {
                    o.push_str("</li>\n");
                    false
                }
            };
            if ouvrir {
                if !numerotee {
                    o.push_str("<ul>\n");
                } else if numero == 1 {
                    o.push_str("<ol>\n");
                } else {
                    o.push_str(&format!("<ol start=\"{numero}\">\n"));
                }
                ouvertes.push((r, numerotee));
            }
            o.push_str("<li>");
            texte.push_str(t.trim_end());
        } else if l.trim().is_empty() {
            // Une ligne vide ne ferme la liste que si ce qui suit n'en fait pas partie
            let suite = lignes[i + 1..].iter().find(|s| !s.trim().is_empty());
            if !suite.is_some_and(|s| element(s).is_some()) {
                break;
            }
        } else if retrait(l) >= 2 && cloture(l).is_none() || !commence_un_bloc(l) {
            texte.push('\n');
            texte.push_str(l.trim());
        } else {
            break;
        }
        i += 1;
    }
    vider(&mut texte, o);
    while let Some((_, n)) = ouvertes.pop() {
        fermer(o, n);
    }
    i
}

/// Mise en forme dans une ligne : code, gras, italique, liens
fn en_ligne(texte: &str, o: &mut String) {
    let t: Vec<char> = texte.chars().collect();
    let paires = paires(&t);
    morceau(&t, &paires, 0, t.len(), 0, o);
}

/// Pour chaque « [ » ou « ( », la place de sa fermeture : calculé en une passe (une suite de crochets ne coûte pas n²)
fn paires(t: &[char]) -> Vec<usize> {
    let mut fin = vec![0; t.len()];
    let (mut crochets, mut rondes) = (Vec::new(), Vec::new());
    let mut i = 0;
    while i < t.len() {
        match t[i] {
            '\\' => i += 1,
            '[' => crochets.push(i),
            '(' => rondes.push(i),
            ']' => {
                if let Some(d) = crochets.pop() {
                    fin[d] = i;
                }
            }
            ')' => {
                if let Some(d) = rondes.pop() {
                    fin[d] = i;
                }
            }
            _ => {}
        }
        i += 1;
    }
    fin
}

/// Rend `t[a..b]`. Une fermeture cherchée en vain ne le sera plus : le coût reste proportionnel à la longueur
fn morceau(t: &[char], paires: &[usize], a: usize, b: usize, profondeur: u32, o: &mut String) {
    let mot = |k: usize| t.get(k).is_some_and(|c| c.is_alphanumeric());
    let blanc = |k: usize| t.get(k).is_none_or(|c| c.is_whitespace());
    let mut sans_fin: Vec<(char, usize)> = Vec::new();
    let mut i = a;
    while i < b {
        let c = t[i];
        match c {
            '\u{1}' => o.push_str("<br>\n"),
            '\\' if i + 1 < b && t[i + 1].is_ascii_punctuation() => {
                i += 1;
                echapper_dans([t[i]], o);
            }
            '`' => {
                let n = t[i..b].iter().take_while(|x| **x == '`').count();
                let mut fin = None;
                if !sans_fin.contains(&('`', n)) {
                    let mut j = i + n;
                    while j < b {
                        let m = t[j..b].iter().take_while(|x| **x == '`').count();
                        if m == n {
                            fin = Some(j);
                            break;
                        }
                        j += m.max(1);
                    }
                    if fin.is_none() {
                        sans_fin.push(('`', n));
                    }
                }
                match fin {
                    Some(j) => {
                        o.push_str("<code>");
                        echapper_dans(t[i + n..j].iter().copied(), o);
                        o.push_str("</code>");
                        i = j + n - 1;
                    }
                    None => {
                        o.extend(std::iter::repeat_n('`', n));
                        i += n - 1;
                    }
                }
            }
            '*' | '_' if profondeur < PROFONDEUR_MAX => {
                let n = if i + 1 < b && t[i + 1] == c { 2 } else { 1 };
                // « _ » au milieu d'un mot (nom_de_fichier) n'est pas une mise en forme
                let ouvre = i + n < b && !blanc(i + n) && (c == '*' || i == 0 || !mot(i - 1));
                let mut fin = None;
                if ouvre && !sans_fin.contains(&(c, n)) {
                    let mut j = i + n + 1;
                    while j + n <= b {
                        let ici = t[j..j + n].iter().all(|x| *x == c) && !blanc(j - 1) && (c == '*' || !mot(j + n));
                        // Une étoile simple ne se ferme pas sur la moitié d'un « ** »
                        if ici && (n == 2 || (t[j - 1] != c && t.get(j + 1) != Some(&c))) {
                            fin = Some(j);
                            break;
                        }
                        j += 1;
                    }
                    if fin.is_none() {
                        sans_fin.push((c, n));
                    }
                }
                match fin {
                    Some(j) => {
                        let balise = if n == 2 { "strong" } else { "em" };
                        o.push_str(&format!("<{balise}>"));
                        morceau(t, paires, i + n, j, profondeur + 1, o);
                        o.push_str(&format!("</{balise}>"));
                        i = j + n - 1;
                    }
                    None => {
                        o.extend(std::iter::repeat_n(c, n));
                        i += n - 1;
                    }
                }
            }
            // Une image « ![…](…) » reste écrite telle quelle
            '[' if profondeur < PROFONDEUR_MAX && (i == 0 || t[i - 1] != '!') => {
                let f = paires[i];
                let g = if f > i && f + 1 < b && t[f + 1] == '(' { paires[f + 1] } else { 0 };
                if g > f && g < b {
                    let cible: String = t[f + 2..g].iter().collect();
                    let cible = cible.split_whitespace().next().unwrap_or("");
                    let bas = cible.to_ascii_lowercase();
                    // Seul le web est cliquable : un lien vers un fichier ou un script ne garde que son texte
                    let lien = bas.starts_with("http://") || bas.starts_with("https://");
                    if lien {
                        o.push_str("<a href=\"");
                        echapper_dans(cible.chars(), o);
                        o.push_str("\">");
                    }
                    morceau(t, paires, i + 1, f, profondeur + 1, o);
                    if lien {
                        o.push_str("</a>");
                    }
                    i = g;
                } else {
                    o.push('[');
                }
            }
            c => echapper_dans([c], o),
        }
        i += 1;
    }
}

// ───────────────────────── Impression ─────────────────────────

/// Résultat d'une étape asynchrone, posé par son rappel sur ce même fil
type Case<T> = Rc<RefCell<Option<Result<T, String>>>>;

fn case<T>() -> Case<T> {
    Rc::new(RefCell::new(None))
}

/// Traite les messages en attente
fn pomper() {
    let mut msg = MSG::default();
    // SAFETY: `msg` est local ; la file est celle de ce fil ; aucun handle n'est attendu
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// Dort jusqu'au prochain message (100 ms au plus : l'annulation est un simple drapeau)
fn dormir(fin: Instant) {
    let ms = fin.saturating_duration_since(Instant::now()).as_millis().min(100) as u32;
    // SAFETY: attente sur la seule file de ce fil
    unsafe {
        MsgWaitForMultipleObjects(None, false, ms, QS_ALLINPUT);
    }
}

/// Pompe les messages jusqu'au rappel (ou ce que `secours` accepte à sa place), à l'annulation ou à l'échéance
fn attendre<T>(c: &Case<T>, annule: &AtomicBool, fin: Instant) -> Result<T, String> {
    attendre_ou(c, annule, fin, || None)
}

fn attendre_ou<T>(c: &Case<T>, annule: &AtomicBool, fin: Instant, secours: impl Fn() -> Option<T>) -> Result<T, String> {
    loop {
        pomper();
        if annule.load(Ordering::SeqCst) {
            return Err(crate::documents::ANNULEE.to_string());
        }
        if let Some(r) = c.borrow_mut().take() {
            return r;
        }
        if let Some(r) = secours() {
            return Ok(r);
        }
        if Instant::now() >= fin {
            return Err(TROP_LONG.to_string());
        }
        dormir(fin);
    }
}

fn erreur(etape: &str, e: impl std::fmt::Display) -> String {
    crate::journal::ecrire(crate::journal::Niveau::Avert, "documents", &format!("PDF, {etape} : {e}"));
    ECHEC.to_string()
}

fn dossier_du_moteur() -> std::path::PathBuf {
    // Dossier à part de celui du coup d'œil : deux environnements d'un même dossier devraient avoir les mêmes options.
    // En test, rien n'est écrit dans les données de l'application
    let donnees = if cfg!(test) { None } else { crate::reglages::dossier_donnees(true) };
    donnees.map(|d| d.join("webview2-pdf")).unwrap_or_else(|| std::env::temp_dir().join("SpaceFiles-webview2-pdf"))
}

/// Fenêtre hôte et contrôle, fermés à la fin quelle qu'elle soit
struct Hote {
    fenetre: HWND,
    controle: Option<ICoreWebView2Controller>,
}

impl Drop for Hote {
    fn drop(&mut self) {
        // SAFETY: créés par ce fil, fermés une seule fois sur lui
        unsafe {
            if let Some(c) = self.controle.take() {
                let _ = c.Close();
            }
            let _ = DestroyWindow(self.fenetre);
        }
    }
}

/// Imprime le fichier HTML `page` dans `sortie` (un fichier qui sera écrasé : toujours un temporaire neuf). Rend les adresses
/// refusées à la page. `lancee` est appelée une fois l'impression demandée au moteur. Bloque l'appelant ; le travail a son
/// propre fil.
pub fn imprimer(page: &Path, sortie: &Path, annule: &AtomicBool, delai: Duration, lancee: &(dyn Fn() + Sync)) -> Result<Vec<String>, String> {
    if !crate::webvue::disponible() {
        return Err(ABSENT.to_string());
    }
    std::thread::scope(|s| {
        let fil = std::thread::Builder::new().name("pdf-webview2".into()).spawn_scoped(s, || {
            let _com = crate::systeme::GardeCom::apartement();
            // SAFETY: fil STA neuf, qui pompe ses messages ; tous les objets WebView2 y naissent et y meurent
            unsafe { sur_ce_fil(page, sortie, annule, Instant::now() + delai, lancee) }
        });
        match fil {
            Ok(f) => f.join().unwrap_or_else(|_| Err(ECHEC.to_string())),
            Err(e) => Err(erreur("fil", e)),
        }
    })
}

unsafe fn sur_ce_fil(page: &Path, sortie: &Path, annule: &AtomicBool, fin: Instant, lancee: &(dyn Fn() + Sync)) -> Result<Vec<String>, String> {
    // Chemins réels : la comparaison « dans le dossier de la page » se fait sur eux
    let illisible = |_| "PAGE ILLISIBLE · VÉRIFIEZ LE FICHIER".to_string();
    let page = std::fs::canonicalize(page).map_err(illisible)?;
    let racine = page.parent().ok_or(ECHEC)?.to_path_buf();
    let nom = page.file_name().ok_or(ECHEC)?.to_string_lossy().into_owned();
    let url = format!("{HOTE}{}", crate::webvue::url_fichier(&nom).trim_start_matches("file:///"));
    let fenetre = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("STATIC"), PCWSTR::null(), WS_POPUP, 0, 0, 800, 600, None, None, None, None)
        .map_err(|e| erreur("fenêtre", e))?;
    let mut hote = Hote { fenetre, controle: None };

    let dossier = dossier_du_moteur();
    let _ = std::fs::create_dir_all(&dossier);
    let options = CoreWebView2EnvironmentOptions::default();
    options.set_additional_browser_arguments(crate::webvue::ARGUMENTS_SANS_RESEAU.to_string());
    let options: ICoreWebView2EnvironmentOptions = options.into();
    let env_pret: Case<ICoreWebView2Environment> = case();
    let c = env_pret.clone();
    let rappel = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |r, env| {
        *c.borrow_mut() = Some(match (r, env) {
            (Ok(()), Some(e)) => Ok(e),
            (r, _) => Err(erreur("environnement", format!("{r:?}"))),
        });
        Ok(())
    }));
    CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &HSTRING::from(dossier.as_os_str()), &options, &rappel).map_err(|e| erreur("environnement", e))?;
    let env = attendre(&env_pret, annule, fin)?;

    let controle_pret: Case<ICoreWebView2Controller> = case();
    let c = controle_pret.clone();
    let rappel = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |r, controle| {
        *c.borrow_mut() = Some(match (r, controle) {
            (Ok(()), Some(x)) => Ok(x),
            (r, _) => Err(erreur("contrôleur", format!("{r:?}"))),
        });
        Ok(())
    }));
    env.CreateCoreWebView2Controller(fenetre, &rappel).map_err(|e| erreur("contrôleur", e))?;
    let controle = attendre(&controle_pret, annule, fin)?;
    hote.controle = Some(controle.clone());
    let _ = controle.SetIsVisible(false);
    let web = controle.CoreWebView2().map_err(|e| erreur("contrôle", e))?;
    // Avant tout chargement : un runtime trop ancien n'imprime pas
    let imprimante: ICoreWebView2_7 = web.cast().map_err(|_| ANCIEN.to_string())?;

    let reglages = web.Settings().map_err(|e| erreur("réglages", e))?;
    reglages.SetIsScriptEnabled(false).map_err(|e| erreur("réglages", e))?;
    reglages.SetAreDefaultScriptDialogsEnabled(false).map_err(|e| erreur("réglages", e))?;
    reglages.SetIsWebMessageEnabled(false).map_err(|e| erreur("réglages", e))?;

    let mut jeton = EventRegistrationToken::default();
    // Une seule navigation, la nôtre : un `<meta refresh>` changerait le document imprimé
    let deja = Cell::new(false);
    let navigation = NavigationStartingEventHandler::create(Box::new(move |_, args| {
        if let Some(args) = args {
            if deja.replace(true) {
                args.SetCancel(true)?;
            }
        }
        Ok(())
    }));
    web.add_NavigationStarting(&navigation, &mut jeton).map_err(|e| erreur("filtre", e))?;
    let neuve = NewWindowRequestedEventHandler::create(Box::new(|_, args| {
        if let Some(args) = args {
            args.SetHandled(true)?;
        }
        Ok(())
    }));
    web.add_NewWindowRequested(&neuve, &mut jeton).map_err(|e| erreur("filtre", e))?;
    // Aucun téléchargement
    if let Ok(web4) = web.cast::<ICoreWebView2_4>() {
        let telechargement = DownloadStartingEventHandler::create(Box::new(|_, args| {
            if let Some(args) = args {
                args.SetCancel(true)?;
                args.SetHandled(true)?;
            }
            Ok(())
        }));
        web4.add_DownloadStarting(&telechargement, &mut jeton).map_err(|e| erreur("filtre", e))?;
    } else {
        return Err(ANCIEN.to_string());
    }
    let refusees: Rc<RefCell<BTreeSet<String>>> = Rc::default();
    web.AddWebResourceRequestedFilter(&HSTRING::from("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL).map_err(|e| erreur("filtre", e))?;
    let (env_filtre, liste) = (env.clone(), refusees.clone());
    let (document_servi, mut octets_servis) = (Cell::new(false), 0u64);
    let filtre = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut uri = PWSTR::null();
        args.Request()?.Uri(&mut uri)?;
        let uri = take_pwstr(uri);
        if uri.get(..5).is_some_and(|d| d.eq_ignore_ascii_case("data:")) {
            return Ok(());
        }
        let mut contexte = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
        args.ResourceContext(&mut contexte)?;
        let fichier = chemin_servi(&racine, &uri).filter(|f| match contexte {
            // Le seul document est la page, une seule fois : ni cadre, ni `<object>`
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => *f == page && !document_servi.replace(true),
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => true,
            _ => false,
        });
        let contenu = fichier.and_then(|f| {
            let taille = std::fs::metadata(&f).ok()?.len();
            let permis = f == page || taille <= RESSOURCE_MAX && octets_servis + taille <= RESSOURCES_MAX;
            let octets = permis.then(|| std::fs::read(&f).ok())??;
            octets_servis += octets.len() as u64;
            Some((f, octets))
        });
        let reponse = match contenu {
            Some((f, octets)) => {
                let flux = SHCreateMemStream(Some(&octets));
                // Sans cache : le même hôte sert tous les dossiers, une réponse gardée passerait d'un document à l'autre
                let mut entetes = format!("Content-Type: {}\r\nCache-Control: no-store", type_mime(&f));
                if f == page {
                    entetes = format!("{entetes}\r\nContent-Security-Policy: {CSP}");
                }
                env_filtre.CreateWebResourceResponse(flux.as_ref(), 200, &HSTRING::from("OK"), &HSTRING::from(entetes))?
            }
            None => {
                // Un document refusé est une navigation (`<meta refresh>`), annulée plus haut : sa requête n'atteint le filtre
                // qu'une fois sur deux selon qui va le plus vite, et rien ne manque au PDF. La compter rendrait le bilan instable
                if contexte != COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
                    noter(&liste, uri);
                }
                env_filtre.CreateWebResourceResponse(None::<&windows::Win32::System::Com::IStream>, 403, &HSTRING::from("Refusé"), &HSTRING::from("Cache-Control: no-store"))?
            }
        };
        args.SetResponse(&reponse)
    }));
    web.add_WebResourceRequested(&filtre, &mut jeton).map_err(|e| erreur("filtre", e))?;

    // Ce que la règle de contenu refuse n'atteint pas le filtre : seul le journal du moteur le dit
    let liste = refusees.clone();
    let journal = DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
        if let Some(args) = args {
            let mut json = PWSTR::null();
            args.ParameterObjectAsJson(&mut json)?;
            let json = take_pwstr(json);
            if let Some(u) = adresse_refusee(&json) {
                noter(&liste, u);
            }
        }
        Ok(())
    }));
    let recepteur = web.GetDevToolsProtocolEventReceiver(w!("Log.entryAdded")).map_err(|e| erreur("journal", e))?;
    recepteur.add_DevToolsProtocolEventReceived(&journal, &mut jeton).map_err(|e| erreur("journal", e))?;
    let active: Case<()> = case();
    let c = active.clone();
    let rappel = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |r, _| {
        *c.borrow_mut() = Some(r.map_err(|e| erreur("journal", e)));
        Ok(())
    }));
    web.CallDevToolsProtocolMethod(w!("Log.enable"), w!("{}"), &rappel).map_err(|e| erreur("journal", e))?;
    attendre(&active, annule, fin)?;

    let chargee: Case<()> = case();
    let c = chargee.clone();
    let charge = NavigationCompletedEventHandler::create(Box::new(move |_, args| {
        if let Some(args) = args {
            let mut ok = BOOL(0);
            args.IsSuccess(&mut ok)?;
            // La première fin seulement compte : les suivantes sont des navigations annulées ci-dessus
            let mut c = c.borrow_mut();
            if c.is_none() {
                *c = Some(if ok.as_bool() { Ok(()) } else { Err("PAGE ILLISIBLE · VÉRIFIEZ LE FICHIER".to_string()) });
            }
        }
        Ok(())
    }));
    web.add_NavigationCompleted(&charge, &mut jeton).map_err(|e| erreur("filtre", e))?;
    let lue: Rc<Cell<Option<Instant>>> = Rc::default();
    if let Ok(web2) = web.cast::<ICoreWebView2_2>() {
        let c = lue.clone();
        let lecture = DOMContentLoadedEventHandler::create(Box::new(move |_, _| {
            c.set(Some(Instant::now()));
            Ok(())
        }));
        web2.add_DOMContentLoaded(&lecture, &mut jeton).map_err(|e| erreur("filtre", e))?;
    }
    web.Navigate(&HSTRING::from(url.as_str())).map_err(|e| erreur("chargement", e))?;
    attendre_ou(&chargee, annule, fin, || lue.get().filter(|t| t.elapsed() >= SURSIS).map(|_| ()))?;

    // A4 avec les fonds, sans en-tête ni pied (adresse et date) ; l'interface existe dès que `ICoreWebView2_7` existe
    let env6: ICoreWebView2Environment6 = env.cast().map_err(|_| ANCIEN.to_string())?;
    let format = env6.CreatePrintSettings().map_err(|e| erreur("format", e))?;
    format.SetShouldPrintHeaderAndFooter(false).map_err(|e| erreur("format", e))?;
    let _ = format.SetPageWidth(8.27);
    let _ = format.SetPageHeight(11.69);
    let _ = format.SetShouldPrintBackgrounds(true);
    let imprimee: Case<()> = case();
    let c = imprimee.clone();
    let rappel = PrintToPdfCompletedHandler::create(Box::new(move |r, ok| {
        *c.borrow_mut() = Some(match r {
            Ok(()) if ok => Ok(()),
            r => Err(erreur("écriture", format!("{r:?}, réussie : {ok}"))),
        });
        Ok(())
    }));
    imprimante.PrintToPdf(&HSTRING::from(sortie.as_os_str()), &format, &rappel).map_err(|e| erreur("impression", e))?;
    lancee();
    if let Err(e) = attendre(&imprimee, annule, fin) {
        // Le moteur tient encore le PDF : attendre son rappel évite de laisser le dossier provisoire derrière
        let limite = Instant::now() + RAPPEL_APRES_ABANDON;
        while imprimee.borrow().is_none() && Instant::now() < limite {
            pomper();
            dormir(limite);
        }
        return Err(e);
    }
    let refusees = refusees.borrow().iter().cloned().collect();
    Ok(refusees)
}

/// Retient une adresse refusée, une fois ; l'icône que le moteur demande de lui-même ne compte pas
fn noter(liste: &RefCell<BTreeSet<String>>, uri: String) {
    let mut l = liste.borrow_mut();
    if l.len() < 1000 && uri.strip_prefix(HOTE) != Some("favicon.ico") {
        l.insert(uri);
    }
}

/// Adresse dont le journal du moteur (`Log.entryAdded`) dit le chargement refusé. Deux formes relevées : « Not allowed to
/// load local resource: file://… » et un message de règle de contenu qui cite l'adresse entre apostrophes
fn adresse_refusee(json: &str) -> Option<String> {
    let texte = json.split_once("\"text\":\"")?.1;
    let mut fin = texte.len();
    let mut echappe = false;
    for (i, c) in texte.char_indices() {
        if c == '"' && !echappe {
            fin = i;
            break;
        }
        echappe = c == '\\' && !echappe;
    }
    let texte = &texte[..fin];
    if let Some(u) = texte.strip_prefix("Not allowed to load local resource: ") {
        return Some(u.to_string());
    }
    if !texte.contains("Content Security Policy") {
        return None;
    }
    texte.split('\'').find(|m| m.contains("://") && !m.contains(' ')).map(str::to_string)
}

/// Le fichier que désigne une adresse de l'hôte fictif, seulement s'il est réellement dans `racine` (chemin réel) ou dessous
fn chemin_servi(racine: &Path, uri: &str) -> Option<PathBuf> {
    if !uri.get(..HOTE.len())?.eq_ignore_ascii_case(HOTE) {
        return None;
    }
    let reste = &uri[HOTE.len()..];
    let reste = decoder(&reste[..reste.find(['?', '#']).unwrap_or(reste.len())])?;
    let mut p = racine.to_path_buf();
    for morceau in reste.split('/') {
        // « . », « .. », point ou espace final (Windows les retire), autre séparateur, lecteur ou flux caché : refusés
        if morceau.is_empty() || morceau.ends_with(['.', ' ']) || morceau.contains(['\\', ':', '\0']) {
            return None;
        }
        p.push(morceau);
    }
    // Le chemin réel : une jonction ou un lien qui sort du dossier ne passe pas
    let vrai = std::fs::canonicalize(p).ok()?;
    (vrai.starts_with(racine) && vrai.is_file()).then_some(vrai)
}

/// Les « %xx » d'une adresse
fn decoder(s: &str) -> Option<String> {
    let mut octets = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if s.as_bytes()[i] == b'%' {
            let h = s.get(i + 1..i + 3).filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))?;
            octets.push(u8::from_str_radix(h, 16).ok()?);
            i += 3;
        } else {
            octets.push(s.as_bytes()[i]);
            i += 1;
        }
    }
    String::from_utf8(octets).ok()
}

fn type_mime(f: &Path) -> &'static str {
    match f.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).as_deref() {
        Some("html" | "htm") => "text/html",
        Some("css") => "text/css",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("bmp") => "image/bmp",
        Some("webp") => "image/webp",
        Some("avif") => "image/avif",
        Some("svg") => "image/svg+xml",
        Some("ico") => "image/x-icon",
        Some("woff") => "font/woff",
        Some("woff2") => "font/woff2",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corps(md: &str) -> String {
        let p = page_markdown("t", md);
        let debut = p.find("<body>\n").unwrap() + 7;
        p[debut..p.find("</body>").unwrap()].to_string()
    }

    #[test]
    fn texte_entierement_echappe() {
        let p = page_texte("a & <b>\"'.txt", "\n<script>alert(\"x\")</script> & 'y'\n</pre><img src=x>");
        assert!(p.contains("<title>a &amp; &lt;b&gt;&quot;&#39;.txt</title>"), "{p}");
        assert!(p.contains("<pre class=\"texte\">\n\n&lt;script&gt;alert(&quot;x&quot;)&lt;/script&gt; &amp; &#39;y&#39;\n&lt;/pre&gt;&lt;img src=x&gt;</pre>"), "{p}");
        assert!(!p.contains("<script") && !p.contains("<img") && p.matches("</pre>").count() == 1);
    }

    #[test]
    fn markdown_blocs() {
        assert_eq!(corps("# Un *titre* #\n###### six\n####### sept"), "<h1>Un <em>titre</em></h1>\n<h6>six</h6>\n<p>####### sept</p>\n");
        assert_eq!(corps("a\nb  \nc\n\nd\n\n---\n"), "<p>a\nb<br>\nc</p>\n<p>d</p>\n<hr>\n");
        assert_eq!(corps("> cité\n> > encore\n"), "<blockquote>\n<p>cité</p>\n<blockquote>\n<p>encore</p>\n</blockquote>\n</blockquote>\n");
        assert_eq!(corps("```rust\nif a < b {}\n**non**\n```\nfin"), "<pre><code>\nif a &lt; b {}\n**non**\n</code></pre>\n<p>fin</p>\n");
        assert_eq!(corps("~~~\n```\n</code>"), "<pre><code>\n```\n&lt;/code&gt;\n</code></pre>\n");
        assert_eq!(corps("    x <y>\n"), "<pre><code>\nx &lt;y&gt;\n</code></pre>\n");
    }

    #[test]
    fn markdown_listes() {
        assert_eq!(corps("- a\n  suite\n  - b\n- c\n\n- d\n"), "<ul>\n<li>a\nsuite<ul>\n<li>b</li>\n</ul>\n</li>\n<li>c</li>\n<li>d</li>\n</ul>\n");
        assert_eq!(corps("3. a\n4. b\ntexte\n\nhors"), "<ol start=\"3\">\n<li>a</li>\n<li>b\ntexte</li>\n</ol>\n<p>hors</p>\n");
        assert_eq!(corps("- a\n1. b"), "<ul>\n<li>a</li>\n</ul>\n<ol>\n<li>b</li>\n</ol>\n");
    }

    #[test]
    fn markdown_en_ligne_et_liens() {
        assert_eq!(corps("**g** *i* __g__ _i_ `<c> *x*` nom_de_fichier 2 * 3 * 4 \\*non\\*"), "<p><strong>g</strong> <em>i</em> <strong>g</strong> <em>i</em> <code>&lt;c&gt; *x*</code> nom_de_fichier 2 * 3 * 4 *non*</p>\n");
        assert_eq!(corps("[**web**](HTTPS://a.fr/x_(y)?q=\"1\"&r=2 \"titre\")"), "<p><a href=\"HTTPS://a.fr/x_(y)?q=&quot;1&quot;&amp;r=2\"><strong>web</strong></a></p>\n");
        // Ni script, ni fichier, ni chemin réseau : le texte reste, sans lien
        assert_eq!(corps("[a](javascript:alert(1)) [b](file:///C:/x) [c](\\\\h\\p) [d](data:text/html,x)"), "<p>a b c d</p>\n");
        assert_eq!(corps("![logo](https://a.fr/x.png) [seul] <b onclick=\"x\">"), "<p>![logo](https://a.fr/x.png) [seul] &lt;b onclick=&quot;x&quot;&gt;</p>\n");
    }

    /// Marques jamais fermées et imbrications profondes : ni pile qui déborde ni temps qui s'envole
    #[test]
    fn markdown_hostile_reste_rapide() {
        let debut = Instant::now();
        for motif in ["*a ", "_a ", "**", "[", "](", "`a ``", ">", "- ", "  - x\n", "[[a](http://b)", "*a* "] {
            let p = page_markdown("t", &motif.repeat(100_000 / motif.len()));
            assert!(!p.is_empty());
        }
        let profond: String = (0..3_000).map(|i| format!("{}- x\n", " ".repeat(i * 2))).collect();
        assert!(page_markdown("t", &profond).matches("<ul>").count() <= PROFONDEUR_MAX as usize);
        assert!(debut.elapsed() < Duration::from_secs(60), "{:?}", debut.elapsed());
    }

    #[test]
    fn adresses_refusees_lues_dans_le_journal() {
        let j = |t: &str| adresse_refusee(&format!("{{\"entry\":{{\"level\":\"error\",\"text\":\"{t}\",\"url\":\"https://x/\"}}}}"));
        assert_eq!(j("Not allowed to load local resource: file://127.0.0.1/c$/x.png").as_deref(), Some("file://127.0.0.1/c$/x.png"));
        assert_eq!(j(r#"Loading the image 'http://a/d.png' violates the following Content Security Policy directive: \"img-src 'self' data:\"."#).as_deref(), Some("http://a/d.png"));
        assert_eq!(j(r#"Executing inline script violates the following Content Security Policy directive: \"default-src 'none'\"."#), None);
        assert_eq!(j("Mixed Content: requested an insecure element 'http://a/d.png'."), None);
        assert_eq!(j("Failed to load resource"), None);
    }

    #[test]
    fn seul_le_dossier_de_la_page_est_servi() {
        let base = std::env::temp_dir().join(format!("ne-servi-{}", std::process::id()));
        std::fs::create_dir_all(base.join("page").join("Sous dossier")).unwrap();
        for f in ["témoin.png", "page/a.png", "page/Sous dossier/é.png"] {
            std::fs::write(base.join(f), b"x").unwrap();
        }
        let racine = std::fs::canonicalize(base.join("page")).unwrap();
        let servi = |u: &str| chemin_servi(&racine, &format!("{HOTE}{u}"));
        assert_eq!(servi("a.png"), Some(racine.join("a.png")));
        assert_eq!(servi("A.PNG?x=1#y"), Some(racine.join("a.png")), "casse ignorée");
        assert_eq!(servi("sous%20DOSSIER/%C3%A9.png"), Some(racine.join("Sous dossier").join("é.png")));
        for u in [
            "../témoin.png",
            "%2e%2e/t%C3%A9moin.png",
            "..%2Ft%C3%A9moin.png",
            "..%5Ct%C3%A9moin.png",
            "Sous%20dossier/../../t%C3%A9moin.png",
            "..%20/t%C3%A9moin.png",
            "C:/Windows/win.ini",
            "C%3A%5CWindows%5Cwin.ini",
            "%5C%5C127.0.0.1%5Cc%24%5Cx.png",
            "//127.0.0.1/c$/x.png",
            "a.png::$DATA",
            "NUL",
            "Sous%20dossier",
            "absent.png",
            "%zz",
        ] {
            assert_eq!(servi(u), None, "{u}");
        }
        for u in ["file:///C:/Windows/win.ini", "file://127.0.0.1/c$/x.png", "https://autre.invalid/a.png"] {
            assert_eq!(chemin_servi(&racine, u), None, "{u}");
        }
        std::fs::remove_dir_all(base).unwrap();
    }
}
