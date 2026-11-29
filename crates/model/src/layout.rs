//! How a hand's tiles fill its eight places: fixed cards first, then the fewest placeholder
//! cards that meet every rule's lower bound, then open places dealt at random. Rules count
//! on top of the hand's fixed cards (see `fixed_in`), so they only draw on unfixed cards.

use crate::model::{CardSet, CountOp, Model, Tile, cards_of, set_cards};
use serde::Serialize;
use zefix_core::cards::Cards;
use zefix_core::game::{Game, Seat};
use zefix_core::scenario::HAND_SIZE;

/// Rules beyond this many in one hand are left out of the layout (not out of the simulation).
const MAX_RULES: usize = 32;
/// Search steps per hand before giving up on proving that the rules cannot be met.
const SEARCH_BUDGET: u32 = 200_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Slot {
    /// A fixed card; `tile` indexes the seat's tiles.
    Card {
        tile: usize,
    },
    /// A card the rule at `tile` needs, of its set but not yet known.
    Rule {
        tile: usize,
    },
    Open,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SeatLayout {
    /// Always `HAND_SIZE` places.
    pub slots: Vec<Slot>,
    /// Rules that hold no place, e.g. "keine Herz", shown beside the places.
    pub badges: Vec<usize>,
    /// Whether some hand of eight meets every rule at once.
    pub fits: bool,
}

/// One layout per seat, indexed by `Seat::index`.
pub fn layout(model: &Model, game: &Game) -> Vec<SeatLayout> {
    let fixed: Vec<Cards> = Seat::ALL
        .iter()
        .map(|&s| cards_of(&model.seat(s).tiles))
        .collect();
    let all_fixed = fixed.iter().fold(Cards::EMPTY, |acc, &c| acc | c);
    Seat::ALL
        .iter()
        .zip(&fixed)
        .map(|(&seat, &mine)| {
            seat_layout(&model.seat(seat).tiles, mine, Cards::ALL - all_fixed, game)
        })
        .collect()
}

#[derive(Clone, Copy, Debug)]
struct Rule {
    tile: usize,
    /// Unfixed cards of the set this hand can still get.
    cards: Cards,
    /// Size of the whole set; the smallest set names a placeholder.
    size: u32,
    lo: u8,
    hi: u8,
}

fn bounds(op: CountOp) -> (u8, u8) {
    const ANY: u8 = HAND_SIZE as u8;
    match op {
        CountOp::AtLeast(n) => (n, ANY),
        CountOp::AtMost(n) => (0, n),
        CountOp::Exactly(n) => (n, n),
        CountOp::Between { min, max } => (min, max),
        CountOp::Zero => (0, 0),
    }
}

fn seat_layout(tiles: &[Tile], mine: Cards, available: Cards, game: &Game) -> SeatLayout {
    let rules: Vec<Rule> = tiles
        .iter()
        .enumerate()
        .filter_map(|(tile, t)| match *t {
            Tile::Count { set, op } => Some(rule(tile, set, op, available, game)),
            Tile::Card(_) => None,
        })
        .take(MAX_RULES)
        .collect();
    let free = HAND_SIZE.saturating_sub(mine.len()) as usize;
    let atoms = atoms(&rules, available);
    let ghosts = minimal_witness(&rules, &atoms, free);
    let fits = ghosts.is_some() && completes(&rules, &atoms, free);
    let ghosts = ghosts.unwrap_or_default();

    let mut slots: Vec<Slot> = tiles
        .iter()
        .enumerate()
        .filter(|(_, t)| matches!(t, Tile::Card(_)))
        .map(|(tile, _)| Slot::Card { tile })
        .collect();
    let owners: Vec<usize> = ghosts
        .iter()
        .filter_map(|&mask| owner(&rules, mask))
        .collect();
    for r in &rules {
        let count = owners.iter().filter(|&&tile| tile == r.tile).count();
        slots.extend(std::iter::repeat_n(Slot::Rule { tile: r.tile }, count));
    }
    slots.truncate(HAND_SIZE as usize);
    slots.resize(HAND_SIZE as usize, Slot::Open);
    let badges = rules
        .iter()
        .filter(|r| !owners.contains(&r.tile))
        .map(|r| r.tile)
        .collect();
    SeatLayout {
        slots,
        badges,
        fits,
    }
}

fn rule(tile: usize, set: CardSet, op: CountOp, available: Cards, game: &Game) -> Rule {
    let all = set_cards(set, game);
    let (lo, hi) = bounds(op);
    Rule {
        tile,
        cards: all & available,
        size: all.len(),
        lo,
        hi,
    }
}

/// Available cards grouped by which rules they count for: (rule mask, cards in the group).
fn atoms(rules: &[Rule], available: Cards) -> Vec<(u32, u8)> {
    let mut atoms: Vec<(u32, u8)> = Vec::new();
    for card in available.iter() {
        let mask = rules
            .iter()
            .enumerate()
            .filter(|(_, r)| r.cards.contains(card))
            .fold(0u32, |acc, (i, _)| acc | 1 << i);
        match atoms.iter_mut().find(|(m, _)| *m == mask) {
            Some((_, n)) => *n += 1,
            None => atoms.push((mask, 1)),
        }
    }
    atoms
}

/// The rule a placeholder stands for: the most specific one it helps reach its lower bound.
fn owner(rules: &[Rule], mask: u32) -> Option<usize> {
    rules
        .iter()
        .enumerate()
        .filter(|&(i, r)| mask & (1 << i) != 0 && r.lo > 0)
        .min_by_key(|&(_, r)| r.size)
        .map(|(_, r)| r.tile)
}

/// A bounded search over how many cards to take from each atom.
struct Search<'a> {
    rules: &'a [Rule],
    atoms: &'a [(u32, u8)],
    counts: Vec<u8>,
    picked: Vec<u32>,
    steps: u32,
}

impl Search<'_> {
    fn new<'a>(rules: &'a [Rule], atoms: &'a [(u32, u8)]) -> Search<'a> {
        Search {
            rules,
            atoms,
            counts: vec![0; rules.len()],
            picked: Vec::new(),
            steps: 0,
        }
    }

    fn lower_met(&self) -> bool {
        self.rules.iter().zip(&self.counts).all(|(r, &n)| n >= r.lo)
    }

    /// Takes exactly `left` more cards from atoms `from..`, within every upper bound, so that
    /// every lower bound is met. `None` if the budget ran out before an answer.
    fn fill(&mut self, from: usize, left: usize) -> Option<bool> {
        self.steps += 1;
        if self.steps > SEARCH_BUDGET {
            return None;
        }
        let Some(&(mask, size)) = self.atoms.get(from) else {
            return Some(left == 0 && self.lower_met());
        };
        let room = self
            .rules
            .iter()
            .zip(&self.counts)
            .enumerate()
            .filter(|(i, _)| mask & (1 << i) != 0)
            .map(|(_, (r, &n))| r.hi.saturating_sub(n))
            .min()
            .unwrap_or(u8::MAX);
        let most = usize::from(size.min(room)).min(left);
        for take in (0..=most).rev() {
            self.add(mask, take, true);
            let found = self.fill(from + 1, left - take);
            self.add(mask, take, false);
            if found != Some(false) {
                if found == Some(true) {
                    self.picked.extend(std::iter::repeat_n(mask, take));
                }
                return found;
            }
        }
        Some(false)
    }

    fn add(&mut self, mask: u32, take: usize, on: bool) {
        // `take` is at most HAND_SIZE, which fits a u8.
        let take = take as u8;
        for (i, n) in self.counts.iter_mut().enumerate() {
            if mask & (1 << i) != 0 {
                *n = if on { *n + take } else { *n - take };
            }
        }
    }
}

/// The fewest cards that meet every lower bound, as one rule mask per card.
fn minimal_witness(rules: &[Rule], atoms: &[(u32, u8)], free: usize) -> Option<Vec<u32>> {
    // Only cards that count for a rule with a lower bound can help reach one.
    let lower: u32 = rules
        .iter()
        .enumerate()
        .filter(|(_, r)| r.lo > 0)
        .fold(0, |acc, (i, _)| acc | 1 << i);
    let useful: Vec<(u32, u8)> = atoms
        .iter()
        .copied()
        .filter(|(m, _)| m & lower != 0)
        .collect();
    (0..=free).find_map(|k| {
        let mut search = Search::new(rules, &useful);
        (search.fill(0, k) == Some(true)).then_some(search.picked)
    })
}

/// Whether the whole hand can be filled without breaking a rule; an exhausted budget counts
/// as yes, so the layout never claims a conflict it has not proven.
fn completes(rules: &[Rule], atoms: &[(u32, u8)], free: usize) -> bool {
    Search::new(rules, atoms).fill(0, free) != Some(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{GameChoice, GameSetup};
    use zefix_core::cards::{Card, Suit};
    use zefix_core::game::PLAYER_COUNT;

    fn game() -> Game {
        GameSetup {
            choice: GameChoice::Sauspiel,
            suit: Suit::Gras,
        }
        .game()
        .unwrap_or_else(|| panic!("game"))
    }

    fn card(s: &str) -> Tile {
        Tile::Card(Card::parse(s).unwrap_or_else(|| panic!("{s}")))
    }

    fn count(set: CardSet, op: CountOp) -> Tile {
        Tile::Count { set, op }
    }

    fn me(tiles: Vec<Tile>) -> SeatLayout {
        let mut model = Model::default();
        model.seat_mut(Seat::Me).tiles = tiles;
        layout(&model, &game()).swap_remove(Seat::Me.index())
    }

    fn rules_in(l: &SeatLayout, tile: usize) -> usize {
        l.slots
            .iter()
            .filter(|&&s| s == Slot::Rule { tile })
            .count()
    }

    #[test]
    fn cards_then_placeholders_then_open() {
        let l = me(vec![
            card("EO"),
            count(CardSet::Trumpf, CountOp::AtLeast(2)),
        ]);
        assert_eq!(l.slots.len(), HAND_SIZE as usize);
        assert_eq!(l.slots[0], Slot::Card { tile: 0 });
        assert_eq!(rules_in(&l, 1), 2);
        assert_eq!(l.slots.iter().filter(|&&s| s == Slot::Open).count(), 5);
        assert!(l.badges.is_empty() && l.fits);
    }

    #[test]
    fn overlapping_rules_share_places() {
        // Two Ober are also two trumps: two places, both named for the narrower rule.
        let l = me(vec![
            count(CardSet::Trumpf, CountOp::AtLeast(2)),
            count(CardSet::Ober, CountOp::AtLeast(2)),
        ]);
        assert_eq!(rules_in(&l, 1), 2);
        assert_eq!(l.badges, vec![0]);
    }

    #[test]
    fn upper_bounds_are_badges_and_conflicts_are_found() {
        let l = me(vec![count(CardSet::Suit(Suit::Herz), CountOp::Zero)]);
        assert_eq!(l.badges, vec![0]);
        assert!(l.fits);
        let l = me(vec![
            count(CardSet::Trumpf, CountOp::AtLeast(6)),
            count(CardSet::Farbe, CountOp::AtLeast(3)),
        ]);
        assert!(!l.fits);
    }

    #[test]
    fn cards_held_elsewhere_are_unavailable() {
        let mut model = Model::default();
        model.seat_mut(Seat::Left).tiles = vec![card("EO"), card("GO"), card("HO")];
        model.seat_mut(Seat::Me).tiles = vec![count(CardSet::Ober, CountOp::AtLeast(2))];
        let l = layout(&model, &game());
        assert!(!l[Seat::Me.index()].fits);
        assert_eq!(l.len(), PLAYER_COUNT);
    }
}
