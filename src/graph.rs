//! Calcul des « lanes » (colonnes) du graphe de commits.
//!
//! Entrée : les commits dans l'ordre topologique (enfants avant parents).
//! Sortie : pour chaque ligne, la lane du commit et les segments à dessiner.
//! Calculé une seule fois par chargement ; l'UI ne fait que lire.

use git2::Oid;

#[derive(Clone, Debug, Default)]
pub struct RowGraph {
    /// Lane où se trouve le nœud du commit
    pub lane: usize,
    /// Une ligne arrive du haut dans la lane du nœud (un enfant l'attendait)
    pub has_top: bool,
    /// Autres lanes qui convergent du haut vers le nœud (fin de branche fusionnée)
    pub incoming: Vec<usize>,
    /// Lanes vers lesquelles partent les arêtes vers les parents (vers le bas)
    pub outgoing: Vec<usize>,
    /// Lanes qui traversent la ligne sans toucher le nœud
    pub passing: Vec<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct GraphLayout {
    pub rows: Vec<RowGraph>,
    pub max_lanes: usize,
}

fn free_slot(lanes: &mut Vec<Option<Oid>>) -> usize {
    match lanes.iter().position(Option::is_none) {
        Some(i) => i,
        None => {
            lanes.push(None);
            lanes.len() - 1
        }
    }
}

pub fn layout<'a>(commits: impl Iterator<Item = (Oid, &'a [Oid])>) -> GraphLayout {
    // lanes[i] = commit attendu en bas de la lane i
    let mut lanes: Vec<Option<Oid>> = Vec::new();
    let mut rows = Vec::new();
    let mut max_lanes = 0;

    for (oid, parents) in commits {
        let matching: Vec<usize> = lanes
            .iter()
            .enumerate()
            .filter(|(_, l)| **l == Some(oid))
            .map(|(i, _)| i)
            .collect();

        let (lane, has_top) = match matching.first() {
            Some(&l) => (l, true),
            None => (free_slot(&mut lanes), false),
        };
        let incoming: Vec<usize> = matching.iter().skip(1).copied().collect();
        lanes[lane] = None;
        for &l in &incoming {
            lanes[l] = None;
        }

        let passing: Vec<usize> = lanes
            .iter()
            .enumerate()
            .filter(|(_, l)| l.is_some())
            .map(|(i, _)| i)
            .collect();

        let mut outgoing = Vec::with_capacity(parents.len());
        for (pi, p) in parents.iter().enumerate() {
            if let Some(existing) = lanes.iter().position(|l| *l == Some(*p)) {
                // Le parent est déjà attendu ailleurs : on rejoint cette lane
                outgoing.push(existing);
            } else if pi == 0 && lanes[lane].is_none() {
                // Premier parent : la branche continue tout droit
                lanes[lane] = Some(*p);
                outgoing.push(lane);
            } else {
                let slot = free_slot(&mut lanes);
                lanes[slot] = Some(*p);
                outgoing.push(slot);
            }
        }

        let widest = std::iter::once(lane)
            .chain(incoming.iter().copied())
            .chain(outgoing.iter().copied())
            .chain(passing.iter().copied())
            .max()
            .unwrap_or(0);
        max_lanes = max_lanes.max(widest + 1);

        rows.push(RowGraph {
            lane,
            has_top,
            incoming,
            outgoing,
            passing,
        });

        while matches!(lanes.last(), Some(None)) {
            lanes.pop();
        }
    }

    GraphLayout { rows, max_lanes }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn oid(n: u8) -> Oid {
        Oid::from_bytes(&[n; 20]).unwrap()
    }

    #[test]
    fn linear_history_stays_in_one_lane() {
        let (a, b, c) = (oid(1), oid(2), oid(3));
        let data = [(a, vec![b]), (b, vec![c]), (c, vec![])];
        let g = layout(data.iter().map(|(o, p)| (*o, p.as_slice())));
        assert_eq!(g.max_lanes, 1);
        assert!(g.rows.iter().all(|r| r.lane == 0));
    }

    #[test]
    fn merge_opens_and_closes_a_lane() {
        // M merge de A (1er parent) et B ; A et B ont pour parent R
        let (m, a, b, r) = (oid(1), oid(2), oid(3), oid(4));
        let data = [(m, vec![a, b]), (a, vec![r]), (b, vec![r]), (r, vec![])];
        let g = layout(data.iter().map(|(o, p)| (*o, p.as_slice())));
        assert_eq!(g.max_lanes, 2);
        assert_eq!(g.rows[0].outgoing, vec![0, 1]);
        assert_eq!(g.rows[2].lane, 1);
        // B rejoint la lane 0 où R est déjà attendu
        assert_eq!(g.rows[2].outgoing, vec![0]);
        assert_eq!(g.rows[3].lane, 0);
    }
}
