use eins_lib::api::PlayRequest;
use eins_lib::cards::{CardTypes, Color, ColorSymbol, WildSymbol};
use eins_lib::game::GameView;
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Strategy {
    priority: Vec<Kind>,
    #[serde(default)]
    when_opponent_has_one: Vec<Kind>,
    wild_color: WildColor,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum WildColor {
    MostHeld,
    Current,
}

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Number,
    Skip,
    Reverse,
    DrawTwo,
    ChooseColor,
    DrawFour,
}

impl From<CardTypes> for Kind {
    fn from(card: CardTypes) -> Self {
        match card {
            CardTypes::Normal(c) => match c.symbol {
                ColorSymbol::DrawTwo => Self::DrawTwo,
                ColorSymbol::Skip => Self::Skip,
                ColorSymbol::Reverse => Self::Reverse,
                _ => Self::Number,
            },
            CardTypes::Wild(c) => match c.symbol {
                WildSymbol::ChooseColor => Self::ChooseColor,
                WildSymbol::DrawFour => Self::DrawFour,
            },
        }
    }
}

pub enum Action {
    Wait,
    Draw,
    Play(PlayRequest),
}

/// The viewer ID disambiguates an empty playable list from another player's turn.
pub fn decide(view: &GameView, viewer: Uuid, strategy: &Strategy) -> Action {
    let Some(turn) = view.turn.as_ref().filter(|t| t.current_player == viewer) else {
        return Action::Wait;
    };
    let urgent = view
        .players
        .iter()
        .any(|p| p.id != viewer && p.card_count == 1);
    let mut priorities = strategy.priority.as_slice();
    if urgent && !strategy.when_opponent_has_one.is_empty() {
        priorities = &strategy.when_opponent_has_one;
    }
    // min_by_key keeps the first card in hand on ties, including unlisted kinds.
    let choice = view
        .hand
        .iter()
        .filter(|c| turn.playable.contains(&c.id))
        .min_by_key(|c| {
            let kind = Kind::from(c.card);
            priorities
                .iter()
                .position(|k| *k == kind)
                .unwrap_or(priorities.len())
        });
    let Some(choice) = choice else {
        return Action::Draw;
    };
    let color = match choice.card {
        CardTypes::Normal(_) => None,
        CardTypes::Wild(_) => Some(match strategy.wild_color {
            WildColor::Current => turn.color,
            WildColor::MostHeld => {
                let mut best = turn.color;
                let mut count = 0;
                for color in [
                    turn.color,
                    Color::Red,
                    Color::Blue,
                    Color::Orange,
                    Color::Green,
                ] {
                    let held = view
                        .hand
                        .iter()
                        .filter(|c| matches!(c.card, CardTypes::Normal(n) if n.color == color))
                        .count();
                    if held > count {
                        best = color;
                        count = held;
                    }
                }
                best
            }
        }),
    };
    Action::Play(PlayRequest {
        card: choice.id,
        color,
        eins: view.hand.len() == 2,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use eins_lib::cards::{get_card, CardReference};
    use eins_lib::game::{HandCard, PlayerView, TurnView};

    #[test]
    fn priorities_change_the_move_but_never_override_legality() {
        let strategy: Strategy = serde_json::from_str(
            r#"{
            "priority": ["number", "draw_four"],
            "when_opponent_has_one": ["draw_four"],
            "wild_color": "most_held"
        }"#,
        )
        .unwrap();
        let me = Uuid::nil();
        let other = Uuid::from_u128(1);
        let wild = CardReference::try_from(4).unwrap();
        let blue = CardReference::try_from(33).unwrap();
        let mut view = GameView {
            game_id: Uuid::from_u128(2),
            state: "Play".into(),
            players: vec![PlayerView {
                id: other,
                nick: "Opponent".into(),
                card_count: 2,
            }],
            hand: [wild, blue]
                .into_iter()
                .map(|id| HandCard {
                    id,
                    card: get_card(&id),
                })
                .collect(),
            top_card: get_card(&CardReference::try_from(8).unwrap()),
            direction: Default::default(),
            turn: Some(TurnView {
                current_player: me,
                color: Color::Red,
                pending_draw: 0,
                playable: vec![wild, blue],
            }),
            winner: None,
        };
        let play = |view: &GameView| match decide(view, me, &strategy) {
            Action::Play(request) => (request.card, request.color, request.eins),
            _ => panic!("expected play"),
        };
        assert_eq!(play(&view), (blue, None, true));
        view.players[0].card_count = 1;
        assert_eq!(play(&view), (wild, Some(Color::Blue), true));
        view.turn.as_mut().unwrap().playable = vec![blue];
        assert_eq!(play(&view), (blue, None, true));
        view.turn.as_mut().unwrap().playable.clear();
        assert!(matches!(decide(&view, me, &strategy), Action::Draw));
        assert!(matches!(decide(&view, other, &strategy), Action::Wait));
        view.turn = None;
        assert!(matches!(decide(&view, me, &strategy), Action::Wait));
    }
}
