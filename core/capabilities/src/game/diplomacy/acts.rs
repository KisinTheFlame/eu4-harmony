//! The actions the diplomacy panel offers the player, each by the game's type
//! of diplomatic action and whether it starts or ends something
//! (docs/game/diplomacy/diplomacy.md, "The diplomacy panel").
//!
//! A type is a token of the game's, the number its key has in saves; the
//! game's table of tokens holds each with its key, and each act's entry there
//! is a dependency point derived directly from this table. An act's name is
//! the capability's that does it, and its details, in parentheses, are the
//! arguments its capability chooses in the window the act opens, by their
//! names.
use eu4_harmony_core_native::points::Point;
use eu4_harmony_remote::diplomacy::{DiplomacyAnswer, Outcome};
use std::collections::HashSet;

macro_rules! acts {
    (
        $d:tt;
        custom {
            $( $Custom:ident $c_token:literal $c_offer:literal $c_name:literal $c_at:literal $c_key:literal; )*
        }
        detailed {
            $( $Detailed:ident $d_token:literal $d_offer:literal $d_name:literal $d_at:literal $d_key:literal ($($detail:ident),+); )*
        }
        simple {
            $( $Simple:ident $s_token:literal $s_offer:literal $s_name:literal $s_at:literal $s_key:literal; )*
        }
    ) => {
        /// One of the actions the diplomacy panel offers.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Act {
            $( $Custom, )*
            $( $Detailed, )*
            $( $Simple, )*
        }

        /// Each act: its type's token, whether it starts something (the
        /// action's offer byte), its name, and where the game's table of
        /// tokens holds the token with its key.
        const ACTS: &[(Act, u32, bool, &str, usize, &str)] = &[
            $( (Act::$Custom, $c_token, $c_offer != 0, $c_name, $c_at, $c_key), )*
            $( (Act::$Detailed, $d_token, $d_offer != 0, $d_name, $d_at, $d_key), )*
            $( (Act::$Simple, $s_token, $s_offer != 0, $s_name, $s_at, $s_key), )*
        ];

        impl Act {
            /// The arguments its capability chooses in the window it opens,
            /// besides the country it is sent to.
            #[cfg(test)]
            pub fn details(self) -> &'static [&'static str] {
                match self {
                    $( Act::$Custom => &[], )*
                    $( Act::$Detailed => &[$(stringify!($detail)),+], )*
                    $( Act::$Simple => &[], )*
                }
            }

            /// Its capability's answer, around what came of it.
            pub fn answer(self, outcome: Outcome) -> DiplomacyAnswer {
                match self {
                    $( Act::$Custom => DiplomacyAnswer::$Custom(outcome), )*
                    $( Act::$Detailed => DiplomacyAnswer::$Detailed(outcome), )*
                    $( Act::$Simple => DiplomacyAnswer::$Simple(outcome), )*
                }
            }
        }

        /// Exhaustive panel-order match generated from this single action
        /// table: maps every `simple` act to `PanelOrder::Simple(Act::...)`,
        /// maps every `custom` act to `None`, and requires the caller to
        /// supply arms for every `detailed` and non-act `DiplomacyRequest`.
        macro_rules! match_panel_order {
            ($d request:expr; typed: { $d($d arm:tt)* }) => {
                match $d request {
                    $( eu4_harmony_remote::diplomacy::DiplomacyRequest::$Simple { country } => Some((country, PanelOrder::Simple(Act::$Simple))), )*
                    $d($d arm)*
                    $( eu4_harmony_remote::diplomacy::DiplomacyRequest::$Custom { .. } )|*
                    | eu4_harmony_remote::diplomacy::DiplomacyRequest::WarGoals { .. }
                    | eu4_harmony_remote::diplomacy::DiplomacyRequest::Options { .. }
                    | eu4_harmony_remote::diplomacy::DiplomacyRequest::AddRival { .. }
                    | eu4_harmony_remote::diplomacy::DiplomacyRequest::RemoveRival { .. }
                    | eu4_harmony_remote::diplomacy::DiplomacyRequest::ScriptedAction { .. } => None,
                }
            };
        }
        pub(super) use match_panel_order;
    };
}

eu4_harmony_core_world::foreign_actions!(acts,$);

/// The token of a scripted diplomatic action, one of
/// `common/new_diplomatic_actions`, whose content key the action holds.
pub use eu4_harmony_core_world::domain::foreign::acts::SCRIPTED;
const SCRIPTED_AT: usize = 0x222b6d8;
const SCRIPTED_KEY: &str = "scriptable_diplomatic_action";

/// The types of diplomatic action whose `ai_accept` the diplomacy panel never
/// shows, though they need an answer (the table at `0x1c35460`).
pub use eu4_harmony_core_world::domain::foreign::acts::NO_ACCEPTANCE;
const NO_ACCEPTANCE_AT: usize = 0x1c35460;

impl Act {
    /// The act of a type, starting or ending.
    pub fn of(token: u32, offer: bool) -> Option<Self> {
        ACTS.iter().find(|a| a.1 == token && a.2 == offer).map(|a| a.0)
    }

    /// The act named so, as its capability is.
    #[cfg(test)]
    pub fn named(name: &str) -> Option<Self> {
        ACTS.iter().find(|a| a.3 == name).map(|a| a.0)
    }

    fn entry(self) -> &'static (Act, u32, bool, &'static str, usize, &'static str) {
        ACTS.iter().find(|a| a.0 == self).expect("every act is in the table")
    }

    #[cfg(test)]
    pub fn token(self) -> u32 {
        self.entry().1
    }

    #[cfg(test)]
    pub fn offer(self) -> bool {
        self.entry().2
    }

    pub fn name(self) -> &'static str {
        self.entry().3
    }

    /// The key of its type in saves, such as `allianceaction`.
    pub fn key(self) -> &'static str {
        self.entry().5
    }
}

fn token_entry_point(at: usize, token: u32, key: &str) -> Point {
    let mut bytes = Vec::with_capacity(4 + key.len() + 1);
    bytes.extend_from_slice(&token.to_le_bytes());
    bytes.extend_from_slice(key.as_bytes());
    bytes.push(0);
    Point::keep_bytes(at, &bytes, "diplomatic action type")
}

/// The token table's entry of each type, and the types without acceptance,
/// derived directly from [`ACTS`], [`SCRIPTED`], and [`NO_ACCEPTANCE`].
pub fn points() -> Vec<Point> {
    let mut seen = HashSet::new();
    let mut points = Vec::new();
    for &(_, token, _, _, at, key) in ACTS {
        if seen.insert(at) {
            points.push(token_entry_point(at, token, key));
        }
    }
    if seen.insert(SCRIPTED_AT) {
        points.push(token_entry_point(SCRIPTED_AT, SCRIPTED, SCRIPTED_KEY));
    }
    let no_acceptance: Vec<u8> = NO_ACCEPTANCE.iter().flat_map(|t| t.to_le_bytes()).collect();
    points.push(Point::keep_bytes(NO_ACCEPTANCE_AT, &no_acceptance, "diplomatic actions without acceptance"));
    points
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::points::{hex, Place};

    #[test]
    fn each_act_has_one_type_and_name() {
        let declared = points();
        for (i, a) in ACTS.iter().enumerate() {
            assert_eq!(Act::of(a.1, a.2), Some(a.0), "{}", a.3);
            assert_eq!(Act::named(a.3), Some(a.0));
            assert!(ACTS[..i].iter().all(|b| b.3 != a.3 && b.0 != a.0), "{} twice", a.3);
            // One type, one key, one place in the table.
            assert!(ACTS.iter().filter(|b| b.1 == a.1).all(|b| b.4 == a.4 && b.5 == a.5), "{}", a.3);
            // Its entry in the token table is kept: the token, then the key, then NUL.
            let expected: Vec<u8> = a.1.to_le_bytes().into_iter().chain(a.5.bytes()).chain([0]).collect();
            let matching: Vec<_> = declared.iter().filter(|p| matches!(p.place, Place::Rva(rva) if rva == a.4)).collect();
            assert_eq!(matching.len(), 1, "{} must have exactly one token-table point", a.3);
            assert_eq!(hex(&matching[0].bytes).unwrap(), expected, "{}", a.3);
        }
        assert_eq!(Act::of(0x293d, false), Some(Act::CancelAlliance));
        assert_eq!(Act::of(SCRIPTED, true), None);
    }
}
