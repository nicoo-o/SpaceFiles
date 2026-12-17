// Terminal intégré (PLAN-TERMINAL). T0 : prototype jetable de session ConPTY, compilé seulement pour les tests.
// T1 : `vt`, l'émulateur (flux d'octets → grille, curseur, historique), sans Win32.
// T2a : `session`, un vrai shell dans une pseudo-console ConPTY (fils de lecture et d'écriture, job qui tue les descendants).

// T2b : `panneau`, l'état d'un terminal affiché (session + émulateur + défilement + sélection + traduction des touches).

#[cfg(test)]
mod essai_t0;
// T4a : arithmétique des onglets du panneau (rang actif, fermeture, libellé)
pub mod onglets;
pub mod panneau;
// T5 : la ligne de saisie (éditeur) et l'historique des commandes (suggestion grise, rappel)
pub mod historique;
// T6 : shell mixte, décide si une ligne soumise passe telle quelle à PowerShell ou par cmd (préfixes `cmd:` / `ps:`)
pub mod melange;
// T7 : complétion par Tab (chemins, commandes, sous-commandes et options d'une base embarquée), module pur
pub mod completion;
// D-T3 : le vrai moteur de Tab de PowerShell (TabExpansion2) dans un processus caché, lancé à la demande et arrêté après inactivité
pub mod moteur_ps;
// T8 : explication hors ligne de la commande ou de l'option tapée (F1), puis aide réelle du programme à la demande
pub mod explication;
// T9 : liens explorateur-terminal (citation des chemins, chemins cliquables dans la sortie), module pur
pub mod epingles;
pub mod liens;
// T13 : la palette (`>`) et le menu d'un fichier posent une commande sur la ligne du terminal (`{fichier}` cité), module pur
pub mod relais;
pub mod saisie;
pub mod session;
// T12 : blocs de commandes (marques OSC 133, repli à l'invite), module pur
pub mod blocs;
// T3 : la souris et la molette vers les programmes plein écran (encodage pur)
pub mod souris;
pub mod vt;
// T15 : explication en français des erreurs fréquentes de la dernière commande (F1 sur une ligne vide), table maison
pub mod erreurs;
// T16 : lignes de `dir` et de `Get-ChildItem` reconnues dans la sortie (Ctrl+clic sur le nom), module pur
pub mod listage;
// T17 : aperçu avant une suppression irréversible
pub mod apercu;
// T18 : session restaurée (dossiers des onglets, jamais les commandes), module pur
pub mod restauration;
