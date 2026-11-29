//! The model as a few bytes for short share links. Query names are left out (they come back
//! as "Frage 1", "Frage 2", …), and so is the text of queries edited with tiles.
//!
//! Layout, all integers one byte unless noted:
//! - header: game choice (bits 5–7), suit (3–4), my position (1–2), has filter (0)
//! - per seat in `Seat::ALL` order: tile count, tiles
//! - query count, per query: header (text mode in bit 7, scope kind in 4–6, scope value in
//!   0–3), then tile count and tiles, or the text
//! - the filter text, if flagged
//!
//! A tile is a card index (`0..DECK_SIZE`) or `RULE | set << 3 | kind`, followed by its count:
//! one byte, `min << 4 | max` for a range, none for "keine". Text is a LEB128 length + UTF-8.

use crate::model::{
    CardSet, CountOp, GameChoice, GameSetup, Model, Position, QueryMode, QueryModel, Scope,
    SeatModel, Tile,
};
use zefix_core::cards::{Card, DECK_SIZE, Suit};
use zefix_core::game::Seat;

const GAMES: [GameChoice; 6] = [
    GameChoice::Sauspiel,
    GameChoice::Solo,
    GameChoice::Wenz,
    GameChoice::Farbwenz,
    GameChoice::Geier,
    GameChoice::Farbgeier,
];
/// Marks a rule tile; card tiles stay below `DECK_SIZE`.
const RULE: u8 = 0x80;
const TEXT_MODE: u8 = 0x80;
const LOW_NIBBLE: u8 = 0x0F;
/// Seven payload bits per LEB128 byte; the eighth says another byte follows.
const LEB_MORE: u8 = 0x80;
const LEB_BITS: u32 = 7;

fn index_of<T: PartialEq>(all: &[T], value: &T) -> u8 {
    // Every table here has fewer than 256 entries.
    all.iter().position(|v| v == value).unwrap_or(0) as u8
}

pub fn encode(model: &Model) -> Vec<u8> {
    let mut out = Vec::new();
    let setup = model.game;
    let game = index_of(&GAMES, &setup.choice);
    let suit = index_of(&Suit::ALL, &setup.suit);
    let position = index_of(&Position::ALL, &model.my_position);
    let filter = u8::from(!model.filter_text.is_empty());
    out.push(game << 5 | suit << 3 | position << 1 | filter);
    for seat in Seat::ALL {
        tiles(&mut out, &model.seat(seat).tiles);
    }
    out.push(model.queries.len().min(u8::MAX.into()) as u8);
    for query in model.queries.iter().take(u8::MAX.into()) {
        let (kind, value) = scope(query.scope);
        let mode = if query.mode == QueryMode::Text {
            TEXT_MODE
        } else {
            0
        };
        out.push(mode | kind << 4 | value);
        match query.mode {
            QueryMode::Visual => tiles(&mut out, &query.tiles),
            QueryMode::Text => text(&mut out, &query.text),
        }
    }
    if filter == 1 {
        text(&mut out, &model.filter_text);
    }
    out
}

fn tiles(out: &mut Vec<u8>, tiles: &[Tile]) {
    out.push(tiles.len().min(u8::MAX.into()) as u8);
    for tile in tiles.iter().take(u8::MAX.into()) {
        match *tile {
            Tile::Card(card) => out.push(card.index()),
            Tile::Count { set, op } => {
                let set = index_of(&CardSet::ALL, &set);
                let (kind, value) = match op {
                    CountOp::AtLeast(n) => (0, Some(n)),
                    CountOp::AtMost(n) => (1, Some(n)),
                    CountOp::Exactly(n) => (2, Some(n)),
                    CountOp::Between { min, max } => (3, Some(min << 4 | max & LOW_NIBBLE)),
                    CountOp::Zero => (4, None),
                };
                out.push(RULE | set << 3 | kind);
                out.extend(value);
            }
        }
    }
}

fn scope(scope: Scope) -> (u8, u8) {
    match scope {
        Scope::Player(seat) => (0, index_of(&Seat::ALL, &seat)),
        Scope::Partner => (1, 0),
        Scope::AnyOther => (2, 0),
        Scope::AllOthers => (3, 0),
        Scope::AtLeast(k) => (4, k & LOW_NIBBLE),
        Scope::AnyOpponent => (5, 0),
        Scope::AllOpponents => (6, 0),
    }
}

fn text(out: &mut Vec<u8>, text: &str) {
    let mut len = text.len();
    loop {
        // The mask keeps seven bits, which fit a u8.
        let byte = (len & usize::from(!LEB_MORE)) as u8;
        len >>= LEB_BITS;
        if len == 0 {
            out.push(byte);
            break;
        }
        out.push(byte | LEB_MORE);
    }
    out.extend_from_slice(text.as_bytes());
}

/// `None` if the bytes are not a model this version wrote.
pub fn decode(bytes: &[u8]) -> Option<Model> {
    let mut r = Reader { bytes, at: 0 };
    let header = r.byte()?;
    let mut game = GameSetup {
        choice: *GAMES.get(usize::from(header >> 5))?,
        suit: *Suit::ALL.get(usize::from(header >> 3 & 0b11))?,
    };
    game.normalize();
    let my_position = *Position::ALL.get(usize::from(header >> 1 & 0b11))?;
    let mut seats: [SeatModel; 4] = Default::default();
    for seat in &mut seats {
        seat.tiles = r.tiles()?;
    }
    let count = r.byte()?;
    let queries = (1..=count)
        .map(|n| r.query(n))
        .collect::<Option<Vec<_>>>()?;
    let filter_text = if header & 1 == 1 {
        r.text()?
    } else {
        String::new()
    };
    (r.at == bytes.len()).then_some(Model {
        game,
        my_position,
        seats,
        queries,
        filter_text,
    })
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn byte(&mut self) -> Option<u8> {
        let b = *self.bytes.get(self.at)?;
        self.at += 1;
        Some(b)
    }

    fn tiles(&mut self) -> Option<Vec<Tile>> {
        let count = self.byte()?;
        (0..count).map(|_| self.tile()).collect()
    }

    fn tile(&mut self) -> Option<Tile> {
        let b = self.byte()?;
        if b & RULE == 0 {
            return (usize::from(b) < DECK_SIZE).then(|| Tile::Card(Card::from_index(b)));
        }
        let set = *CardSet::ALL.get(usize::from(b >> 3 & LOW_NIBBLE))?;
        let op = match b & 0b111 {
            0 => CountOp::AtLeast(self.byte()?),
            1 => CountOp::AtMost(self.byte()?),
            2 => CountOp::Exactly(self.byte()?),
            3 => {
                let v = self.byte()?;
                CountOp::Between {
                    min: v >> 4,
                    max: v & LOW_NIBBLE,
                }
            }
            4 => CountOp::Zero,
            _ => return None,
        };
        Some(Tile::Count { set, op })
    }

    fn query(&mut self, n: u8) -> Option<QueryModel> {
        let header = self.byte()?;
        let value = header & LOW_NIBBLE;
        let scope = match header >> 4 & 0b111 {
            0 => Scope::Player(*Seat::ALL.get(usize::from(value))?),
            1 => Scope::Partner,
            2 => Scope::AnyOther,
            3 => Scope::AllOthers,
            4 => Scope::AtLeast(value),
            5 => Scope::AnyOpponent,
            6 => Scope::AllOpponents,
            _ => return None,
        };
        let name = format!("Frage {n}");
        Some(if header & TEXT_MODE != 0 {
            QueryModel {
                mode: QueryMode::Text,
                text: self.text()?,
                ..QueryModel::visual(&name, scope, Vec::new())
            }
        } else {
            QueryModel::visual(&name, scope, self.tiles()?)
        })
    }

    fn text(&mut self) -> Option<String> {
        let mut len = 0usize;
        let mut shift = 0;
        loop {
            let b = self.byte()?;
            len |= usize::from(b & !LEB_MORE).checked_shl(shift)?;
            if b & LEB_MORE == 0 {
                break;
            }
            shift += LEB_BITS;
        }
        let end = self.at.checked_add(len)?;
        let text = String::from_utf8(self.bytes.get(self.at..end)?.to_vec()).ok()?;
        self.at = end;
        Some(text)
    }
}
