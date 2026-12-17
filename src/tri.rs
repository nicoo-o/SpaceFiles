// Tri stable partagé des chemins froids (palette, Santé du PC, terminal, réglages, assistant…), étape O4 de la taille de l'exe.
//
// Pourquoi : chaque appel à `slice::sort_by` ou `sort_by_key` instancie tout le tri stable de la bibliothèque standard
// (driftsort : quicksort, fusion, petits tris, pivot) pour son type et sa fermeture, soit 6 à 7 Ko de code par appel.
// La carte du lieur de l'O4 (`docs/mesures/o4-2026-12-09.md`) en comptait 56, soit 367 Ko sur 5,8 Mo. Ici, le tri
// porte sur des indices `usize` avec une fermeture `dyn` : une seule instance du tri pour tout le programme, et pour
// chaque appel il ne reste qu'une petite fermeture et l'application de la permutation.
//
// Même résultat que `sort_by` (tri stable : deux éléments égaux gardent leur ordre). Coût : un appel indirect par
// comparaison et un vecteur d'indices. Réservé aux listes courtes ou hors du rendu : le tri d'un dossier
// (`dossier::trier`), le regroupement de la liste (`app`), l'analyse d'un disque et le rendu gardent `sort_by`.

use std::cmp::Ordering;

/// Trie `v` comme `v.sort_by(cmp)` (stable), sans instancier le tri de la bibliothèque standard pour `T`.
pub fn trier_par<T>(v: &mut [T], mut cmp: impl FnMut(&T, &T) -> Ordering) {
    if v.len() < 2 {
        return;
    }
    let ordre = ordre_stable(v.len(), &mut |a, b| cmp(&v[a], &v[b]));
    appliquer(v, ordre);
}

/// Trie `v` comme `v.sort_by_key(cle)` (stable ; la clé est recalculée à chaque comparaison, comme dans la bibliothèque standard).
pub fn trier_par_cle<T, K: Ord>(v: &mut [T], mut cle: impl FnMut(&T) -> K) {
    trier_par(v, |a, b| cle(a).cmp(&cle(b)));
}

/// Ordre stable des indices `0..n` : la seule instance du tri stable pour tous les appelants (d'où `inline(never)`).
#[inline(never)]
fn ordre_stable(n: usize, cmp: &mut dyn FnMut(usize, usize) -> Ordering) -> Vec<usize> {
    let mut ordre: Vec<usize> = (0..n).collect();
    ordre.sort_by(|&a, &b| cmp(a, b));
    ordre
}

/// Met `v[i]` à la place de l'ancien `v[ordre[i]]`, sur place, cycle par cycle (n échanges au plus, aucune copie de `T`).
fn appliquer<T>(v: &mut [T], mut ordre: Vec<usize>) {
    for debut in 0..ordre.len() {
        let mut j = debut;
        loop {
            let k = ordre[j];
            // Position déjà à sa place (ou cycle déjà traité) : marquée par ordre[j] == j
            ordre[j] = j;
            if k == debut || k == j {
                break;
            }
            v.swap(j, k);
            j = k;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Générateur pseudo-aléatoire déterministe (xorshift) : pas de dépendance pour les tests
    fn suite(graine: u64, n: usize, modulo: u64) -> Vec<u64> {
        let mut x = graine | 1;
        (0..n)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                x % modulo
            })
            .collect()
    }

    #[test]
    fn meme_ordre_que_sort_by_avec_des_egalites() {
        for (graine, n, modulo) in [(1, 0, 5), (2, 1, 5), (3, 2, 2), (4, 17, 3), (5, 100, 10), (6, 1000, 7), (7, 5000, 1000)] {
            // (clé, rang d'origine) : le rang rend visible toute perte de stabilité
            let v: Vec<(u64, usize)> = suite(graine, n, modulo).into_iter().enumerate().map(|(i, c)| (c, i)).collect();
            let mut attendu = v.clone();
            attendu.sort_by(|a, b| a.0.cmp(&b.0));
            let mut obtenu = v.clone();
            trier_par(&mut obtenu, |a, b| a.0.cmp(&b.0));
            assert_eq!(obtenu, attendu, "graine {graine}, n = {n}");
            let mut decroissant = v.clone();
            trier_par_cle(&mut decroissant, |a| std::cmp::Reverse(a.0));
            let mut attendu_dec = v;
            attendu_dec.sort_by_key(|a| std::cmp::Reverse(a.0));
            assert_eq!(decroissant, attendu_dec, "graine {graine}, n = {n} (décroissant)");
        }
    }

    #[test]
    fn deja_trie_et_inverse() {
        let mut v: Vec<String> = (0..300).map(|i| format!("{i:04}")).collect();
        let attendu = v.clone();
        trier_par(&mut v, |a, b| a.cmp(b));
        assert_eq!(v, attendu);
        v.reverse();
        trier_par_cle(&mut v, |s| s.clone());
        assert_eq!(v, attendu);
    }

    #[test]
    fn permutation_appliquee_sur_place() {
        // Cycles de longueurs variées, points fixes compris
        let mut v = vec!['a', 'b', 'c', 'd', 'e', 'f'];
        appliquer(&mut v, vec![2, 0, 1, 3, 5, 4]);
        assert_eq!(v, vec!['c', 'a', 'b', 'd', 'f', 'e']);
    }
}
