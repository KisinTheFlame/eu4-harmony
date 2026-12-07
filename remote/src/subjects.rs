//! Subjects: the interactions the subjects view offers the player toward one
//! of the player's subjects, each named by the game's key for it, such as
//! `scutage`, and carrying one out, as the view's button does. Annexing and
//! integrating a subject are the diplomacy panel's (`diplomacy.annex`,
//! `diplomacy.integrate`).
use crate::choices::Choice;
use crate::{CountryTag, ProvinceId};
use serde::{Deserialize, Serialize};

group! {
    /// The interactions with the player's subjects.
    "subject": SubjectRequest, SubjectAnswer;

    /// Live liberty desire of one of the player's subjects, as the game
    /// computes it from its current modifiers, relations and active subject
    /// interactions. All numeric values are integer thousandths of a percent
    /// (50000 is 50%). Refused (`rejected`) when the country is not a subject
    /// of the player's.
    game LibertyDesire "liberty_desire" {
        /// The subject.
        subject: CountryTag,
    } -> SubjectLibertyDesire, "liberty_desire (clamped effective value), raw (unclamped sum before the game's min/max bounds), disloyal_at (the game's HIGH_LIBERTY_DESIRE threshold) and disloyal (whether liberty_desire >= disloyal_at); all numeric fields in integer thousandths";
    /// The interactions the game has for the player toward a subject: those
    /// the player's country may use at all, each with whether the player can
    /// now and, when not, the reasons its tooltip gives; one going on is
    /// `active`, and doing it again stops it. A colonial subject whose type
    /// the view lets the player release has `release_colony` among them,
    /// the view's "Give Independence to Colony".
    game Options "options" {
        /// The subject.
        subject: CountryTag,
    } -> Vec<SubjectInteraction>, "the interactions: interaction (its key), name, active, liberty_desire_change (integer thousandths added to raw liberty desire when toggled now, null when not modeled), can, reasons, cost";
    /// Carries out an interaction with a subject, or stops one going on, as
    /// the subjects view's button does. `release_colony` gives the colony its
    /// independence, as a free nation. `rejected` when the game does not let
    /// the player, with its reasons; `invalid_argument` for an interaction
    /// the game has not.
    game Interact "interact" {
        /// The subject.
        subject: CountryTag,
        /// The interaction's key, as `subject.options` lists it, such as
        /// `scutage`.
        interaction: String,
        /// The third country some interactions are about.
        third_party: Option<CountryTag>,
        /// The province some interactions are about, as their window has the
        /// player pick it: the one given (`grant_province`), claimed
        /// (`grant_core_claim`), given back (`return_land`), fortified
        /// (`fortify_march`) or taken (`seize_territory`).
        province: Option<ProvinceId>,
    } -> (), "nothing: the game carried it out";
}

/// Live liberty desire of a subject, in integer thousandths of a percent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, crate::shape::Shaped)]
pub struct SubjectLibertyDesire {
    /// Clamped effective liberty desire (integer thousandths, 0..=100000 in vanilla).
    pub liberty_desire: i32,
    /// Unclamped sum before the game's `MIN_LIBERTY_DESIRE` / `MAX_LIBERTY_DESIRE` bounds (integer thousandths).
    pub raw: i32,
    /// Threshold at or above which the subject is disloyal (`HIGH_LIBERTY_DESIRE`, 50000 in vanilla).
    pub disloyal_at: i32,
    /// Whether `liberty_desire >= disloyal_at`.
    pub disloyal: bool,
}

/// An interaction with a subject.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, crate::shape::Shaped)]
pub struct SubjectInteraction {
    /// The game's key for it, such as `scutage` or `place_relative_on_throne`.
    pub interaction: String,
    /// Its name, as the view shows it, in the player language.
    pub name: String,
    /// It is going on with this subject, and doing it again stops it.
    pub active: bool,
    /// Immediate change to the subject's raw liberty desire (in integer
    /// thousandths) if carried out now (negative when cancelling an active
    /// interaction), for ongoing interactions driven by a single define
    /// (`embargo_rivals`, `support_loyalists`, `send_officers`, `divert_trade`);
    /// null otherwise.
    pub liberty_desire_change: Option<i32>,
    #[serde(flatten)]
    pub choice: Choice,
}
