//! Moving scenarios in and out of the app: share links that restore the UI state, TOML for
//! the CLI and for AI assistants, and importing either. Links carry the compact encoding
//! (`compact.rs`) under `LINK_KEY`; older links with the model's serde JSON still open.

use crate::compact;
use crate::model::{GameChoice, GameSetup, Model, Position, QueryMode, QueryModel, Scope};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use zefix_core::cards::Card;
use zefix_core::game::{Game, GameKind, Seat};
use zefix_core::scenario::{Config, Scenario};

/// Marks the model in a link's fragment; the digit versions the encoding.
const LINK_KEY: &str = "s2=";
/// Links from before the compact encoding: the model's serde JSON.
const JSON_LINK_KEY: &str = "s1=";

const INCOMPLETE: &str = "Der Link ist unvollständig.";
const UNKNOWN: &str = "Der Link passt nicht zu dieser Version von zefix!.";

/// Fragment (without `#`) that restores `model`, except for query names.
pub fn fragment(model: &Model) -> String {
    format!(
        "{LINK_KEY}{}",
        URL_SAFE_NO_PAD.encode(compact::encode(model))
    )
}

/// The model in a link, a bare fragment, or anything containing one.
pub fn from_link(text: &str) -> Option<Result<Model, String>> {
    if let Some(bytes) = payload(text, LINK_KEY) {
        return Some(bytes.and_then(|b| compact::decode(&b).ok_or_else(|| UNKNOWN.to_string())));
    }
    let bytes = payload(text, JSON_LINK_KEY)?;
    Some(bytes.and_then(|json| serde_json::from_slice(&json).map_err(|_| UNKNOWN.to_string())))
}

/// The decoded bytes after `key`, if `text` has it.
fn payload(text: &str, key: &str) -> Option<Result<Vec<u8>, String>> {
    let start = text.find(key)? + key.len();
    let encoded: String = text
        .get(start..)?
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .collect();
    Some(
        URL_SAFE_NO_PAD
            .decode(encoded)
            .map_err(|_| INCOMPLETE.to_string()),
    )
}

pub fn to_toml(model: &Model, game: &Game) -> String {
    toml::to_string(&model.spec(game).to_config()).unwrap_or_default()
}

/// A model built from outside input, with what it had to leave out.
#[derive(serde::Serialize)]
pub struct Imported {
    pub model: Model,
    pub dropped: Vec<String>,
}

/// Accepts a share link or a TOML scenario.
pub fn import(text: &str) -> Result<Imported, String> {
    if let Some(model) = from_link(text) {
        return model.map(|model| Imported {
            model,
            dropped: Vec::new(),
        });
    }
    // Compiling first reports every error with its position, including query-language ones.
    Scenario::from_toml(text).map_err(|e| render_error(&e))?;
    let cfg: Config = toml::from_str(text).map_err(|e| e.to_string())?;
    from_config(cfg)
}

fn render_error(e: &zefix_core::scenario::ScenarioError) -> String {
    match std::error::Error::source(e) {
        Some(source) if matches!(e, zefix_core::scenario::ScenarioError::Toml(_)) => {
            format!("{e}: {source}")
        }
        _ => e.to_string(),
    }
}

fn from_config(cfg: Config) -> Result<Imported, String> {
    let mut dropped = Vec::new();
    let mut model = Model {
        game: game_setup(cfg.game),
        queries: Vec::new(),
        ..Model::default()
    };
    if let Some(table) = cfg.table {
        model.my_position = my_position(table.vorhand);
    }
    for name in &cfg.me.cards {
        let card = Card::parse(name).ok_or_else(|| format!("unbekannte Karte {name}"))?;
        model
            .seat_mut(Seat::Me)
            .tiles
            .push(crate::model::Tile::Card(card));
    }
    if !cfg.me.slots.is_empty() {
        dropped.push("Slots (die Oberfläche kennt nur feste Karten und Regeln)".to_string());
    }
    if cfg.iterations.is_some() || cfg.seed.is_some() {
        dropped.push("iterations und seed (die Genauigkeit wählst du oben)".to_string());
    }
    model.filter_text = cfg.me.filter.unwrap_or_default();
    model.queries = cfg
        .queries
        .into_iter()
        .map(|q| QueryModel {
            mode: QueryMode::Text,
            text: q.expr,
            ..QueryModel::visual(&q.name, Scope::AnyOther, Vec::new())
        })
        .collect();
    Ok(Imported { model, dropped })
}

fn game_setup(kind: GameKind) -> GameSetup {
    let (choice, suit) = match kind {
        GameKind::Sauspiel { called } => (GameChoice::Sauspiel, Some(called)),
        GameKind::Solo { trump } => (GameChoice::Solo, Some(trump)),
        GameKind::Wenz => (GameChoice::Wenz, None),
        GameKind::Farbwenz { trump } => (GameChoice::Farbwenz, Some(trump)),
        GameKind::Geier => (GameChoice::Geier, None),
        GameKind::Farbgeier { trump } => (GameChoice::Farbgeier, Some(trump)),
    };
    let mut setup = GameSetup {
        choice,
        suit: suit.unwrap_or(Model::default().game.suit),
    };
    setup.normalize();
    setup
}

/// The position whose Vorhand sits at `vorhand`, as seen from me.
fn my_position(vorhand: Seat) -> Position {
    Position::ALL
        .into_iter()
        .find(|&me| Position::First.seat(me) == vorhand)
        .unwrap_or(Position::First)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{CardSet, CountOp, Tile};
    use zefix_core::cards::Suit;

    fn sample() -> Model {
        let mut model = Model::default();
        model.game.choice = GameChoice::Solo;
        model.game.suit = Suit::Eichel;
        model.my_position = Position::Third;
        model.seat_mut(Seat::Me).tiles = ["EO", "GO", "S10"]
            .iter()
            .filter_map(|c| Card::parse(c).map(Tile::Card))
            .collect();
        model.seat_mut(Seat::Left).tiles = vec![Tile::Count {
            set: CardSet::Suit(Suit::Gras),
            op: CountOp::Zero,
        }];
        model.filter_text = "across.count(trumpf) >= 2 or right.has(SO)".into();
        model
    }

    fn game(model: &Model) -> Game {
        model.game.game().unwrap_or_else(|| panic!("invalid game"))
    }

    /// What a short link keeps: query names become "Frage n", tile queries lose their text.
    fn as_linked(mut model: Model) -> Model {
        for (i, q) in model.queries.iter_mut().enumerate() {
            q.name = format!("Frage {}", i + 1);
            if q.mode == QueryMode::Visual {
                q.text.clear();
            }
        }
        model
    }

    #[test]
    fn links_restore_the_model() {
        let mut model = sample();
        model.queries.push(QueryModel {
            mode: QueryMode::Text,
            text: "left.frei(gras) or right.has(SO)".into(),
            ..QueryModel::visual("x", Scope::AtLeast(2), Vec::new())
        });
        model.queries.push(QueryModel::visual(
            "y",
            Scope::Player(Seat::Across),
            vec![
                Tile::Count {
                    set: CardSet::Ober,
                    op: CountOp::Between { min: 1, max: 3 },
                },
                Tile::Count {
                    set: CardSet::Suit(Suit::Herz),
                    op: CountOp::Exactly(2),
                },
            ],
        ));
        let link = format!("https://zefix.markusziller.de/#{}", fragment(&model));
        assert_eq!(from_link(&link), Some(Ok(as_linked(model))));
    }

    #[test]
    fn default_link_is_short() {
        assert!(
            fragment(&Model::default()).len() < 20,
            "{}",
            fragment(&Model::default())
        );
    }

    #[test]
    fn json_links_still_open() {
        let model = sample();
        let json = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&model).unwrap_or_default());
        assert_eq!(from_link(&format!("#s1={json}")), Some(Ok(model)));
    }

    #[test]
    fn broken_links_are_errors() {
        assert!(matches!(from_link("#s2=%%%"), Some(Err(_))));
        assert!(matches!(from_link("#s2=AAAA"), Some(Err(_))));
        assert!(matches!(from_link("#s1=%%%"), Some(Err(_))));
        assert!(matches!(from_link("#s1=e30"), Some(Err(_))));
        assert_eq!(from_link("https://example.org/"), None);
    }

    #[test]
    fn toml_round_trip_keeps_the_scenario() {
        let model = sample();
        let game = game(&model);
        let text = to_toml(&model, &game);
        let imported = import(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        assert!(imported.dropped.is_empty(), "{:?}", imported.dropped);
        let back = imported.model;
        assert_eq!(back.game, model.game);
        assert_eq!(back.my_position, model.my_position);
        assert_eq!(back.spec(&game), model.spec(&game));
    }

    #[test]
    fn imports_files_and_names_what_it_drops() {
        let imported =
            import(include_str!("../../../scenarios/ober.toml")).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(imported.dropped.len(), 2, "{:?}", imported.dropped);
        assert_eq!(imported.model.queries.len(), 3);
        assert_eq!(imported.model.game.suit, Suit::Schellen);
    }

    #[test]
    fn import_errors_point_at_the_problem() {
        let err = import("[game]\ntype = \"solo\"\ntrump = \"eichel\"\n[[query]]\nname = \"x\"\nwhere = \"me.count(trumf) > 1\"")
            .err()
            .unwrap_or_default();
        assert!(err.contains("trumf"), "{err}");
        let err = import("[game]\ntype = ").err().unwrap_or_default();
        assert!(err.contains("line 2"), "{err}");
    }
}
