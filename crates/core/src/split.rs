//! How the trumps fall among the other three players. Deals are counted per seat
//! (left, across, right) and grouped regardless of who holds which count: 4-3-3, 3-4-3 and
//! 3-3-4 are one split.

use crate::game::{Game, PLAYER_COUNT, Seat};
use crate::lang::eval::Deal;
use crate::scenario::HAND_SIZE;

const OTHERS: usize = PLAYER_COUNT - 1;
/// Trump counts one hand can have: `0..=HAND_SIZE`.
const COUNTS: usize = HAND_SIZE as usize + 1;
const CELLS: usize = COUNTS * COUNTS * COUNTS;

/// Trump counts of left, across and right, in that order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SeatCounts(pub [u8; OTHERS]);

impl SeatCounts {
    /// The same counts largest first, which names the split.
    pub fn sorted(self) -> SeatCounts {
        let mut counts = self.0;
        counts.sort_unstable_by(|a, b| b.cmp(a));
        SeatCounts(counts)
    }

    fn cell(self) -> usize {
        let [a, b, c] = self.0.map(usize::from);
        (a * COUNTS + b) * COUNTS + c
    }

    fn from_cell(cell: usize) -> SeatCounts {
        let digits = [
            cell / (COUNTS * COUNTS),
            cell / COUNTS % COUNTS,
            cell % COUNTS,
        ];
        // Each digit is below COUNTS, which fits a u8.
        SeatCounts(digits.map(|n| n as u8))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrderCount {
    pub seats: SeatCounts,
    pub deals: u64,
}

/// One split with how often each seat order of it occurred.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SplitCount {
    /// Largest first.
    pub split: SeatCounts,
    pub deals: u64,
    /// Most frequent first.
    pub orders: Vec<OrderCount>,
}

/// Deals per seat order, one cell per (left, across, right) triple.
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
        // At most HAND_SIZE trumps per hand, which fits a u8.
        let seats =
            SeatCounts(Seat::OTHERS.map(|s| (deal.hands[s.index()] & game.trumps).len() as u8));
        if let Some(cell) = self.deals.get_mut(seats.cell()) {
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
        let mut splits: Vec<SplitCount> = Vec::new();
        let occurred = self
            .deals
            .iter()
            .enumerate()
            .filter(|&(_, &deals)| deals > 0);
        for (cell, &deals) in occurred {
            let seats = SeatCounts::from_cell(cell);
            let order = OrderCount { seats, deals };
            match splits.iter_mut().find(|s| s.split == seats.sorted()) {
                Some(split) => {
                    split.deals += deals;
                    split.orders.push(order);
                }
                None => splits.push(SplitCount {
                    split: seats.sorted(),
                    deals,
                    orders: vec![order],
                }),
            }
        }
        for split in &mut splits {
            split
                .orders
                .sort_by(|x, y| y.deals.cmp(&x.deals).then(y.seats.cmp(&x.seats)));
        }
        splits.sort_by(|x, y| y.deals.cmp(&x.deals).then(y.split.cmp(&x.split)));
        splits
    }
}
