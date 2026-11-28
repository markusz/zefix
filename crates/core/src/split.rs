//! How the trumps fall among the other three players, e.g. 4-3-3, regardless of who holds
//! which count: 4-3-3, 3-4-3 and 3-3-4 are one split.

use crate::game::{Game, PLAYER_COUNT, Seat};
use crate::lang::eval::Deal;
use crate::scenario::HAND_SIZE;

const OTHERS: usize = PLAYER_COUNT - 1;
/// Trump counts one hand can have: `0..=HAND_SIZE`.
const COUNTS: usize = HAND_SIZE as usize + 1;
const CELLS: usize = COUNTS * COUNTS * COUNTS;

/// Trump counts of the other players, largest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Split(pub [u8; OTHERS]);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SplitCount {
    pub split: Split,
    pub deals: u64,
}

/// Deals per split, one cell per sorted triple of counts.
#[derive(Clone, Debug)]
pub struct SplitTally {
    deals: Vec<u64>,
}

impl Default for SplitTally {
    fn default() -> SplitTally {
        SplitTally {
            deals: vec![0; CELLS],
        }
    }
}

impl SplitTally {
    pub fn record(&mut self, game: &Game, deal: &Deal) {
        let mut counts = Seat::OTHERS.map(|s| (deal.hands[s.index()] & game.trumps).len() as usize);
        counts.sort_unstable_by(|a, b| b.cmp(a));
        let [a, b, c] = counts;
        if let Some(cell) = self.deals.get_mut((a * COUNTS + b) * COUNTS + c) {
            *cell += 1;
        }
    }

    pub fn merge(&mut self, other: &SplitTally) {
        for (a, b) in self.deals.iter_mut().zip(&other.deals) {
            *a += b;
        }
    }

    /// Splits that occurred, most frequent first.
    pub fn counts(&self) -> Vec<SplitCount> {
        let mut counts: Vec<SplitCount> = self
            .deals
            .iter()
            .enumerate()
            .filter(|&(_, &deals)| deals > 0)
            .map(|(cell, &deals)| SplitCount {
                split: Split(
                    [
                        cell / (COUNTS * COUNTS),
                        cell / COUNTS % COUNTS,
                        cell % COUNTS,
                    ]
                    .map(|n| n as u8),
                ),
                deals,
            })
            .collect();
        counts.sort_by(|x, y| y.deals.cmp(&x.deals).then(y.split.cmp(&x.split)));
        counts
    }
}
