use crate::{
    commands::{self, write, Block},
    domain::{MAX_LIBERTY_DESIRE, MIN_LIBERTY_DESIRE},
    Country, Ctx, GResult, Tag,
};
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{
        campaign::{functions, tag},
        SubjectType,
    },
    points::{GameFunction, Point},
};
use eu4_harmony_remote::subjects::TributeType;
/// An interaction: its key, its number (the key's token), the static object
/// the game keeps it in, that object's class, and the define global RVA added
/// to raw liberty desire while ongoing (for single-define ongoing interactions
/// in `0x3ca1a0`); [`points`] keeps where the game's static initializer makes
/// the object and where `0x3ca1a0` reads each define.
pub struct Interaction {
    pub key: &'static str,
    pub token: u32,
    pub object: usize,
    pub class: usize,
    pub liberty_desire_define: Option<usize>,
}

pub const INTERACTIONS: &[Interaction] = &[
    Interaction { key: "placate_rulers", token: 0x31d9, object: 0x1fd5238, class: 0x1ce6d80, liberty_desire_define: None },
    Interaction { key: "knowledge_sharing", token: 0x3776, object: 0x1fd5248, class: 0x1ce6f30, liberty_desire_define: None },
    Interaction { key: "change_colonial_type", token: 0x3bb4, object: 0x1fd5258, class: 0x1ce6ea0, liberty_desire_define: None },
    Interaction { key: "upgrade_subject_type", token: 0x3bb9, object: 0x1fd5268, class: 0x1ce6ee8, liberty_desire_define: None },
    Interaction { key: "embargo_rivals", token: 0x31da, object: 0x1fd5278, class: 0x1ce6e58, liberty_desire_define: Some(EMBARGO_RIVALS_LIBERTY) },
    Interaction { key: "place_relative_on_throne", token: 0x31dd, object: 0x1fd5288, class: 0x1ce6dc8, liberty_desire_define: None },
    Interaction { key: "enforce_religion", token: 0x31de, object: 0x1fd5298, class: 0x1ce6e10, liberty_desire_define: None },
    Interaction { key: "scutage", token: 0x31df, object: 0x1fd52a8, class: 0x1ce6af8, liberty_desire_define: None },
    Interaction { key: "subsidize_armies", token: 0x31e0, object: 0x1fd52b8, class: 0x1ce6b40, liberty_desire_define: None },
    Interaction { key: "enforce_culture", token: 0x3220, object: 0x1fd52c8, class: 0x1ce6a68, liberty_desire_define: None },
    Interaction { key: "siphon_income", token: 0x3221, object: 0x1fd52d8, class: 0x1ce6ab0, liberty_desire_define: None },
    Interaction { key: "seize_court_resources", token: 0x3d87, object: 0x1fd52e8, class: 0x1ce6a20, liberty_desire_define: None },
    Interaction { key: "request_extra_levies", token: 0x3d88, object: 0x1fd52f8, class: 0x1ce6990, liberty_desire_define: None },
    Interaction { key: "grant_administrative_autonomy", token: 0x3d89, object: 0x1fd5308, class: 0x1ce69d8, liberty_desire_define: None },
    Interaction { key: "support_loyalists", token: 0x3222, object: 0x1fd5318, class: 0x1ce6ca8, liberty_desire_define: Some(SUPPORT_LOYALISTS_LIBERTY) },
    Interaction { key: "send_officers", token: 0x3223, object: 0x1fd5328, class: 0x1ce6cf0, liberty_desire_define: Some(SEND_OFFICERS_LIBERTY) },
    Interaction { key: "divert_trade", token: 0x3224, object: 0x1fd5338, class: 0x1ce6c60, liberty_desire_define: Some(DIVERT_TRADE_LIBERTY) },
    Interaction { key: "fortify_march", token: 0x31e1, object: 0x1fd5348, class: 0x1ce6bd0, liberty_desire_define: None },
    Interaction { key: "seize_territory", token: 0x3225, object: 0x1fd5358, class: 0x1ce6c18, liberty_desire_define: None },
    Interaction { key: "start_colonial_war", token: 0x3226, object: 0x1fd5368, class: 0x1ce6b88, liberty_desire_define: None },
    Interaction { key: "replace_governor", token: 0x3227, object: 0x1fd5378, class: 0x1ce6618, liberty_desire_define: None },
    Interaction { key: "grant_province", token: 0x324a, object: 0x1fd54b8, class: 0x1ce6588, liberty_desire_define: None },
    Interaction { key: "grant_core_claim", token: 0x324b, object: 0x1fd54a8, class: 0x1ce65d0, liberty_desire_define: None },
    Interaction { key: "sacrifice_ruler", token: 0x3304, object: 0x1fd5498, class: 0x1ce64f8, liberty_desire_define: None },
    Interaction { key: "sacrifice_heir", token: 0x3305, object: 0x1fd5488, class: 0x1ce6540, liberty_desire_define: None },
    Interaction { key: "increase_tariffs", token: 0x324d, object: 0x1fd5388, class: 0x1ce6468, liberty_desire_define: None },
    Interaction { key: "decrease_tariffs", token: 0x324e, object: 0x1fd5398, class: 0x1ce64b0, liberty_desire_define: None },
    Interaction { key: "customize_subject", token: 0x3306, object: 0x1fd53a8, class: 0x1ce6900, liberty_desire_define: None },
    Interaction { key: "takeondebt", token: 0x3469, object: 0x1fd53b8, class: 0x1ce6948, liberty_desire_define: None },
    Interaction { key: "bestow_gifts", token: 0x35cc, object: 0x1fd53c8, class: 0x1ce6870, liberty_desire_define: None },
    Interaction { key: "send_additional_troops", token: 0x35cd, object: 0x1fd53d8, class: 0x1ce68b8, liberty_desire_define: None },
    Interaction { key: "demand_artifacts", token: 0x35ce, object: 0x1fd53e8, class: 0x1ce6798, liberty_desire_define: None },
    Interaction { key: "demand_additional_tribute", token: 0x35cf, object: 0x1fd53f8, class: 0x1ce67e0, liberty_desire_define: None },
    Interaction { key: "force_seppuku", token: 0x35f9, object: 0x1fd5408, class: 0x1ce6828, liberty_desire_define: None },
    Interaction { key: "return_land", token: 0x35fa, object: 0x1fd5418, class: 0x1ce6708, liberty_desire_define: None },
    Interaction { key: "contribute_to_capital", token: 0x35fb, object: 0x1fd5428, class: 0x1ce6750, liberty_desire_define: None },
    Interaction { key: "conscript_general", token: 0x35fc, object: 0x1fd5438, class: 0x1ce63d8, liberty_desire_define: None },
    Interaction { key: "force_isolation", token: 0x35fd, object: 0x1fd5448, class: 0x1ce6420, liberty_desire_define: None },
    Interaction { key: "press_sailors", token: 0x33b4, object: 0x1fd5458, class: 0x1ce6390, liberty_desire_define: None },
    Interaction { key: "allow_settlement_growth", token: 0x3a94, object: 0x1fd5468, class: 0x1ce6348, liberty_desire_define: None },
    Interaction { key: "block_settlement_growth", token: 0x3a93, object: 0x1fd5478, class: 0x1ce6300, liberty_desire_define: None },
];

/// A subject's unclamped liberty desire in integer thousandths, as the game
/// computes it from modifiers, relations and active subject interactions:
/// `(subject, out, modifiers_values, tooltip_or_null, indent, invert_colors) -> out`.
pub const LIBERTY_DESIRE: GameFunction<6> = GameFunction::at(0x3ca1a0);
/// `NCountry` defines in integer thousandths: disloyalty threshold, clamped
/// effective bounds, per-source influence clamp bounds, and the four ongoing
/// interactions added directly in `0x3ca1a0`.
pub const HIGH_LIBERTY_DESIRE: usize = 0x233daf0;
pub const MIN_LIBERTY_DESIRE_INFLUENCE: usize = 0x233ddf4;
pub const MAX_LIBERTY_DESIRE_INFLUENCE: usize = 0x233dda8;
pub const EMBARGO_RIVALS_LIBERTY: usize = 0x233dd50;
pub const SUPPORT_LOYALISTS_LIBERTY: usize = 0x233dd54;
pub const SEND_OFFICERS_LIBERTY: usize = 0x233dd48;
pub const DIVERT_TRADE_LIBERTY: usize = 0x233dd4c;

/// An interaction's methods, by vtable offset: its name, (interaction, out
/// `std::string`), localized; its own conditions, (interaction, command,
/// reasons), with the reasons appended to a `std::string` or null; whether the
/// overlord may use it at all, (interaction, overlord's tag); and the bit of
/// a subject's interactions going on that is its, (interaction), 0 for one
/// that does not go on.
pub const NAME: usize = 0x10;
pub const CONDITIONS: usize = 0x28;
pub const FOR_OVERLORD: usize = 0x30;
pub const ONGOING: usize = 0x38;
/// The `subject` command's check of an interaction, (command, reasons): the
/// subject is the overlord's, its type allows the interaction, the command
/// stops it only while it goes on, then the interaction's own conditions.
pub const CHECK: GameFunction<2> = GameFunction::at(0xaf3e70);
/// Whether a subject type allows an interaction, (the type's interactions,
/// interaction); a subject's type is the game's own getter's
/// ([`functions::SUBJECT_TYPE`]).
pub const TYPE_ALLOWS: GameFunction<2> = GameFunction::at(0xb22910);
/// A country's overlord's valid byte, the tag's last; the subject's
/// interactions going on, a bit set of u32 words.
pub const OVERLORD_VALID: usize = Country::OVERLORD + tag::VALID / 8;
pub const ONGOING_BITS: usize = 0x78;
/// The subjects view's button that gives a colonial subject its
/// independence, offered with the interactions under this key.
pub const RELEASE_COLONY: &str = "release_colony";
/// `release_colony`'s check, (command): its two countries valid, and the
/// first's subject type one that may be released ([`CAN_RELEASE_AND_PLAY`]).
pub const RELEASE_CHECK: GameFunction<1> = GameFunction::at(0x2a2910);
/// `(country, text) -> bool`: whether the country may release a colony now,
/// as the button's tooltip asks it, writing why not into the `std::string`
/// text: only the multiplayer option against ruining a nation that lost a
/// war refuses it.
pub const MAY_RELEASE: GameFunction<2> = GameFunction::at(0x3ce0b0);
/// A subject type's `can_release_and_play`, a byte: the subjects view
/// offers releasing a subject of it.
pub const CAN_RELEASE_AND_PLAY: usize = eu4_harmony_core_native::objects::SubjectType::CAN_RELEASE_AND_PLAY;
/// What the player does releasing a colony, as its refusals say.
pub const RELEASE: &str = "release this colony";
/// The tokens `release_colony`'s writer writes the subject and the overlord
/// by.
pub const SUBJECT_TOKEN: u32 = 0x2992;
pub const OVERLORD_TOKEN: u32 = 0x2993;

/// Whether a subject type can send tribute (Mandate of Heaven DLC active and
/// `CSubjectType + 0x14e` `can_send_tribute` set): `(subject_type) -> bool`.
pub const CAN_SEND_TRIBUTE: GameFunction<1> = GameFunction::at(0xb225d0);
/// `CSubjectTribute` vtable used by `0x2bf050`, `0xb1b350`, `0xb1bcc0` and
/// `0xb1b280`.
pub const SUBJECT_TRIBUTE_VTABLE: usize = 0x1c7b340;
/// `CSubjectTribute::GetAmount(tribute, out_i32) -> out_i32`: estimated yearly
/// tribute in integer thousandths (`0` for `none` or insufficient base).
pub const TRIBUTE_AMOUNT: GameFunction<2> = GameFunction::at(0xb1b350);
/// `CSubjectTribute::IsBlocked(tribute, reasons_or_null) -> bool`: checks
/// zero-amount (for non-`none` when campaign started) and the 1-month
/// `0x35bf` cooldown on the subject, appending localized tooltip reasons when
/// `reasons_or_null != 0`.
pub const TRIBUTE_BLOCKED: GameFunction<2> = GameFunction::at(0xb1bcc0);
/// `CSubjectTribute::GetTypeName(tribute, out_std_string) -> out_std_string`:
/// localized tribute type name (`NOTHING`, `HINT_DUCATS_TITLE`, `ADM_POWER`,
/// `DIP_POWER`, `MIL_POWER`, `manpower`).
pub const TRIBUTE_TYPE_NAME: GameFunction<2> = GameFunction::at(0xb1b280);
/// `set_tribute_type` command vtable, check (`IsValid`, slot `+0x40`), and
/// command token (`0x35c0`).
pub const SET_TRIBUTE_VTABLE: usize = 0x1c53090;
pub const SET_TRIBUTE_CHECK_RVA: usize = 0x2bf050;
pub const SET_TRIBUTE_COMMAND_TOKEN: u32 = 0x35c0;
/// Current tribute type byte (`0..=5`, `6` unset) on `CCountry`.
pub const COUNTRY_TRIBUTE_TYPE: usize = Country::TRIBUTE_TYPE;
/// Subject cooldown vector `{ token: u32, expiry: i32 }` begin/end on `CCountry`.
pub const COUNTRY_COOLDOWNS_BEGIN: usize = 0xeb8;
pub const COUNTRY_COOLDOWNS_END: usize = 0xec0;
/// Token for `tribute_type` (both the cooldown entry key and the command key).
pub const TRIBUTE_TYPE_TOKEN: u32 = 0x35bf;
/// Token for `subject_country` in `set_tribute_type`.
pub const SUBJECT_COUNTRY_TOKEN: u32 = 0x3018;
/// What the player does changing a subject's tribute type, as refusals say.
pub const SET_TRIBUTE: &str = "change this subject's tribute type";

/// Game enum byte (`0..=5`) stored at `CCountry + 0x28a6` and written by
/// `set_tribute_type`.
pub const fn tribute_code(kind: TributeType) -> u8 {
    match kind {
        TributeType::None => 0,
        TributeType::Cash => 1,
        TributeType::Adm => 2,
        TributeType::Dip => 3,
        TributeType::Mil => 4,
        TributeType::Manpower => 5,
    }
}

/// Maps a `CCountry + 0x28a6` byte (`0..=5`) to a [`TributeType`]; returns
/// `None` for the unset sentinel (`6`) or any unknown value.
pub const fn tribute_from_code(code: u8) -> Option<TributeType> {
    match code {
        0 => Some(TributeType::None),
        1 => Some(TributeType::Cash),
        2 => Some(TributeType::Adm),
        3 => Some(TributeType::Dip),
        4 => Some(TributeType::Mil),
        5 => Some(TributeType::Manpower),
        _ => None,
    }
}

/// Stack-constructed `CSubjectTribute` (0x20 bytes), matching `0x2bf050`.
#[repr(C)]
pub struct SubjectTribute {
    vtable: usize,
    kind: u32,
    _pad0: u32,
    subject: u64,
    pub tribute_type: u8,
    _pad1: [u8; 3],
    pub(super) base: i32,
}

impl SubjectTribute {
    pub fn new(m: &Memory, subject: Tag, tribute_type: TributeType) -> Self {
        Self {
            vtable: m.at(SUBJECT_TRIBUTE_VTABLE),
            kind: 0x165,
            _pad0: 0,
            subject: subject.0,
            tribute_type: tribute_code(tribute_type),
            _pad1: [0; 3],
            base: -1000,
        }
    }
}

pub fn points() -> Vec<Point> {
    // Each interaction's class, and its object, as its initializer makes it.
    let mut points = vec![
        Point::keep(0x81ca2usize, "48 8d 05 d7 50 c6 01", "subject interaction placate_rulers").uses(&[0x1ce6d80]),
        Point::keep(0x81cb0usize, "48 89 05 81 35 f5 01", "subject interaction placate_rulers").uses(&[0x1fd5238]),
        Point::keep(0x81d52usize, "48 8d 05 d7 51 c6 01", "subject interaction knowledge_sharing").uses(&[0x1ce6f30]),
        Point::keep(0x81d60usize, "48 89 05 e1 34 f5 01", "subject interaction knowledge_sharing").uses(&[0x1fd5248]),
        Point::keep(0x81e02usize, "48 8d 05 97 50 c6 01", "subject interaction change_colonial_type").uses(&[0x1ce6ea0]),
        Point::keep(0x81e10usize, "48 89 05 41 34 f5 01", "subject interaction change_colonial_type").uses(&[0x1fd5258]),
        Point::keep(0x81eb2usize, "48 8d 05 2f 50 c6 01", "subject interaction upgrade_subject_type").uses(&[0x1ce6ee8]),
        Point::keep(0x81ec0usize, "48 89 05 a1 33 f5 01", "subject interaction upgrade_subject_type").uses(&[0x1fd5268]),
        Point::keep(0x81f62usize, "48 8d 05 ef 4e c6 01", "subject interaction embargo_rivals").uses(&[0x1ce6e58]),
        Point::keep(0x81f70usize, "48 89 05 01 33 f5 01", "subject interaction embargo_rivals").uses(&[0x1fd5278]),
        Point::keep(0x82012usize, "48 8d 05 af 4d c6 01", "subject interaction place_relative_on_throne").uses(&[0x1ce6dc8]),
        Point::keep(0x82020usize, "48 89 05 61 32 f5 01", "subject interaction place_relative_on_throne").uses(&[0x1fd5288]),
        Point::keep(0x820c2usize, "48 8d 05 47 4d c6 01", "subject interaction enforce_religion").uses(&[0x1ce6e10]),
        Point::keep(0x820d0usize, "48 89 05 c1 31 f5 01", "subject interaction enforce_religion").uses(&[0x1fd5298]),
        Point::keep(0x82172usize, "48 8d 05 7f 49 c6 01", "subject interaction scutage").uses(&[0x1ce6af8]),
        Point::keep(0x82180usize, "48 89 05 21 31 f5 01", "subject interaction scutage").uses(&[0x1fd52a8]),
        Point::keep(0x82222usize, "48 8d 05 17 49 c6 01", "subject interaction subsidize_armies").uses(&[0x1ce6b40]),
        Point::keep(0x82230usize, "48 89 05 81 30 f5 01", "subject interaction subsidize_armies").uses(&[0x1fd52b8]),
        Point::keep(0x822d2usize, "48 8d 05 8f 47 c6 01", "subject interaction enforce_culture").uses(&[0x1ce6a68]),
        Point::keep(0x822e0usize, "48 89 05 e1 2f f5 01", "subject interaction enforce_culture").uses(&[0x1fd52c8]),
        Point::keep(0x82382usize, "48 8d 05 27 47 c6 01", "subject interaction siphon_income").uses(&[0x1ce6ab0]),
        Point::keep(0x82390usize, "48 89 05 41 2f f5 01", "subject interaction siphon_income").uses(&[0x1fd52d8]),
        Point::keep(0x82432usize, "48 8d 05 e7 45 c6 01", "subject interaction seize_court_resources").uses(&[0x1ce6a20]),
        Point::keep(0x82440usize, "48 89 05 a1 2e f5 01", "subject interaction seize_court_resources").uses(&[0x1fd52e8]),
        Point::keep(0x824e2usize, "48 8d 05 a7 44 c6 01", "subject interaction request_extra_levies").uses(&[0x1ce6990]),
        Point::keep(0x824f0usize, "48 89 05 01 2e f5 01", "subject interaction request_extra_levies").uses(&[0x1fd52f8]),
        Point::keep(0x82592usize, "48 8d 05 3f 44 c6 01", "subject interaction grant_administrative_autonomy").uses(&[0x1ce69d8]),
        Point::keep(0x825a0usize, "48 89 05 61 2d f5 01", "subject interaction grant_administrative_autonomy").uses(&[0x1fd5308]),
        Point::keep(0x82642usize, "48 8d 05 5f 46 c6 01", "subject interaction support_loyalists").uses(&[0x1ce6ca8]),
        Point::keep(0x82650usize, "48 89 05 c1 2c f5 01", "subject interaction support_loyalists").uses(&[0x1fd5318]),
        Point::keep(0x826f2usize, "48 8d 05 f7 45 c6 01", "subject interaction send_officers").uses(&[0x1ce6cf0]),
        Point::keep(0x82700usize, "48 89 05 21 2c f5 01", "subject interaction send_officers").uses(&[0x1fd5328]),
        Point::keep(0x827a2usize, "48 8d 05 b7 44 c6 01", "subject interaction divert_trade").uses(&[0x1ce6c60]),
        Point::keep(0x827b0usize, "48 89 05 81 2b f5 01", "subject interaction divert_trade").uses(&[0x1fd5338]),
        Point::keep(0x82852usize, "48 8d 05 77 43 c6 01", "subject interaction fortify_march").uses(&[0x1ce6bd0]),
        Point::keep(0x82860usize, "48 89 05 e1 2a f5 01", "subject interaction fortify_march").uses(&[0x1fd5348]),
        Point::keep(0x82902usize, "48 8d 05 0f 43 c6 01", "subject interaction seize_territory").uses(&[0x1ce6c18]),
        Point::keep(0x82910usize, "48 89 05 41 2a f5 01", "subject interaction seize_territory").uses(&[0x1fd5358]),
        Point::keep(0x829b2usize, "48 8d 05 cf 41 c6 01", "subject interaction start_colonial_war").uses(&[0x1ce6b88]),
        Point::keep(0x829c0usize, "48 89 05 a1 29 f5 01", "subject interaction start_colonial_war").uses(&[0x1fd5368]),
        Point::keep(0x82a62usize, "48 8d 05 af 3b c6 01", "subject interaction replace_governor").uses(&[0x1ce6618]),
        Point::keep(0x82a70usize, "48 89 05 01 29 f5 01", "subject interaction replace_governor").uses(&[0x1fd5378]),
        Point::keep(0x82b12usize, "48 8d 05 6f 3a c6 01", "subject interaction grant_province").uses(&[0x1ce6588]),
        Point::keep(0x82b20usize, "48 89 05 91 29 f5 01", "subject interaction grant_province").uses(&[0x1fd54b8]),
        Point::keep(0x82bc2usize, "48 8d 05 07 3a c6 01", "subject interaction grant_core_claim").uses(&[0x1ce65d0]),
        Point::keep(0x82bd0usize, "48 89 05 d1 28 f5 01", "subject interaction grant_core_claim").uses(&[0x1fd54a8]),
        Point::keep(0x82c72usize, "48 8d 05 7f 38 c6 01", "subject interaction sacrifice_ruler").uses(&[0x1ce64f8]),
        Point::keep(0x82c80usize, "48 89 05 11 28 f5 01", "subject interaction sacrifice_ruler").uses(&[0x1fd5498]),
        Point::keep(0x82d22usize, "48 8d 05 17 38 c6 01", "subject interaction sacrifice_heir").uses(&[0x1ce6540]),
        Point::keep(0x82d30usize, "48 89 05 51 27 f5 01", "subject interaction sacrifice_heir").uses(&[0x1fd5488]),
        Point::keep(0x82dd2usize, "48 8d 05 8f 36 c6 01", "subject interaction increase_tariffs").uses(&[0x1ce6468]),
        Point::keep(0x82de0usize, "48 89 05 a1 25 f5 01", "subject interaction increase_tariffs").uses(&[0x1fd5388]),
        Point::keep(0x82e82usize, "48 8d 05 27 36 c6 01", "subject interaction decrease_tariffs").uses(&[0x1ce64b0]),
        Point::keep(0x82e90usize, "48 89 05 01 25 f5 01", "subject interaction decrease_tariffs").uses(&[0x1fd5398]),
        Point::keep(0x82f32usize, "48 8d 05 c7 39 c6 01", "subject interaction customize_subject").uses(&[0x1ce6900]),
        Point::keep(0x82f40usize, "48 89 05 61 24 f5 01", "subject interaction customize_subject").uses(&[0x1fd53a8]),
        Point::keep(0x82fe2usize, "48 8d 05 5f 39 c6 01", "subject interaction takeondebt").uses(&[0x1ce6948]),
        Point::keep(0x82ff0usize, "48 89 05 c1 23 f5 01", "subject interaction takeondebt").uses(&[0x1fd53b8]),
        Point::keep(0x83092usize, "48 8d 05 d7 37 c6 01", "subject interaction bestow_gifts").uses(&[0x1ce6870]),
        Point::keep(0x830a0usize, "48 89 05 21 23 f5 01", "subject interaction bestow_gifts").uses(&[0x1fd53c8]),
        Point::keep(0x83142usize, "48 8d 05 6f 37 c6 01", "subject interaction send_additional_troops").uses(&[0x1ce68b8]),
        Point::keep(0x83150usize, "48 89 05 81 22 f5 01", "subject interaction send_additional_troops").uses(&[0x1fd53d8]),
        Point::keep(0x831f2usize, "48 8d 05 9f 35 c6 01", "subject interaction demand_artifacts").uses(&[0x1ce6798]),
        Point::keep(0x83200usize, "48 89 05 e1 21 f5 01", "subject interaction demand_artifacts").uses(&[0x1fd53e8]),
        Point::keep(0x832a2usize, "48 8d 05 37 35 c6 01", "subject interaction demand_additional_tribute").uses(&[0x1ce67e0]),
        Point::keep(0x832b0usize, "48 89 05 41 21 f5 01", "subject interaction demand_additional_tribute").uses(&[0x1fd53f8]),
        Point::keep(0x83352usize, "48 8d 05 cf 34 c6 01", "subject interaction force_seppuku").uses(&[0x1ce6828]),
        Point::keep(0x83360usize, "48 89 05 a1 20 f5 01", "subject interaction force_seppuku").uses(&[0x1fd5408]),
        Point::keep(0x83402usize, "48 8d 05 ff 32 c6 01", "subject interaction return_land").uses(&[0x1ce6708]),
        Point::keep(0x83410usize, "48 89 05 01 20 f5 01", "subject interaction return_land").uses(&[0x1fd5418]),
        Point::keep(0x834b2usize, "48 8d 05 97 32 c6 01", "subject interaction contribute_to_capital").uses(&[0x1ce6750]),
        Point::keep(0x834c0usize, "48 89 05 61 1f f5 01", "subject interaction contribute_to_capital").uses(&[0x1fd5428]),
        Point::keep(0x83562usize, "48 8d 05 6f 2e c6 01", "subject interaction conscript_general").uses(&[0x1ce63d8]),
        Point::keep(0x83570usize, "48 89 05 c1 1e f5 01", "subject interaction conscript_general").uses(&[0x1fd5438]),
        Point::keep(0x83612usize, "48 8d 05 07 2e c6 01", "subject interaction force_isolation").uses(&[0x1ce6420]),
        Point::keep(0x83620usize, "48 89 05 21 1e f5 01", "subject interaction force_isolation").uses(&[0x1fd5448]),
        Point::keep(0x836c2usize, "48 8d 05 c7 2c c6 01", "subject interaction press_sailors").uses(&[0x1ce6390]),
        Point::keep(0x836d0usize, "48 89 05 81 1d f5 01", "subject interaction press_sailors").uses(&[0x1fd5458]),
        Point::keep(0x83772usize, "48 8d 05 cf 2b c6 01", "subject interaction allow_settlement_growth").uses(&[0x1ce6348]),
        Point::keep(0x83780usize, "48 89 05 e1 1c f5 01", "subject interaction allow_settlement_growth").uses(&[0x1fd5468]),
        Point::keep(0x83822usize, "48 8d 05 d7 2a c6 01", "subject interaction block_settlement_growth").uses(&[0x1ce6300]),
        Point::keep(0x83830usize, "48 89 05 41 1c f5 01", "subject interaction block_settlement_growth").uses(&[0x1fd5478]),
    ];
    points.extend([
        Point::keep(CHECK, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20 4c 8b 99 98 00 00 00", "subject interaction check"),
        // The check: the subject's type allows it, then the bit of the
        // interactions going on, then the interaction's own conditions.
        Point::keep(0xaf3ee6usize, "48 8b cf e8 02 3b 8e ff 48 85 c0 74 6d 49 8b d3 48 8b c8 e8 12 ea 02 00", "subject interaction type"),
        Point::keep(0xaf3f02usize, "49 8b 03 49 8b cb ff 50 38 85 c0 74 2e 80 bf f7 18 00 00 00", "subject interaction going on")
            .uses(&[ONGOING, OVERLORD_VALID]),
        Point::keep(0xaf3f2busize, "8b 44 97 78", "subject interactions going on").uses(&[ONGOING_BITS]),
        Point::keep(0xaf3f4ausize, "48 8b 01", "subject interaction conditions"),
        Point::keep(0xaf3f5cusize, "48 ff 60 28", "subject interaction conditions call").uses(&[CONDITIONS]),
        Point::keep(0xaf3e35usize, "48 8b 01 48 8b 53 50 ff 50 30", "subject interaction for the overlord").uses(&[FOR_OVERLORD]),
        Point::keep(TYPE_ALLOWS, "44 0f b6 42 08 4c 8b c9", "subject type allows"),
        // The interaction's name, as its class's own method writes it.
        Point::keep(0xaf9dc0usize, "40 53 48 83 ec 20 48 8b da 45 33 c9 48 8b cb 48 8d", "subject interaction name"),
        Point::method(0x1ce6dc8, NAME, 0xaf9dc0, "subject interaction name"),
        // The command writes the interaction's number, the object's `+8`.
        Point::keep(0xaf3c58usize, "48 8b 87 98 00 00 00 48 85 c0 74 11 44 8b 40 08 ba db 31 00 00", "subject command interaction"),
        // Releasing a colony: the command's check reads the subject type's
        // byte, the button's tooltip asks the multiplayer option, and the
        // command writes its two countries by these tokens.
        Point::keep(RELEASE_CHECK, "48 83 ec 28 4c 8b 49 50 4c 8b d1", "release colony check"),
        Point::keep(0x2a2952usize, "80 b8 42 01 00 00 00", "subject type can_release_and_play").uses(&[CAN_RELEASE_AND_PLAY]),
        Point::keep(MAY_RELEASE, "48 89 5c 24 10 48 89 74 24 20 55 57 41 54 41 56 41 57", "may release a colony"),
        Point::keep(0x2a1b69usize, "ba 92 29 00 00", "release colony command's subject").uses(&[SUBJECT_TOKEN as usize]),
        Point::keep(0x2a1c0ausize, "ba 93 29 00 00", "release colony command's overlord").uses(&[OVERLORD_TOKEN as usize]),
        // Subject liberty desire calculation, bounds, disloyalty threshold,
        // per-source influence clamp and the four single-define ongoing
        // subject interactions read directly inside `0x3ca1a0`.
        Point::keep(LIBERTY_DESIRE, "4c 89 4c 24 20 4c 89 44 24 18 48 89 54 24 10 48 89 4c 24 08 55 53 56 57", "subject liberty desire"),
        Point::keep(0x3cd790usize, "41 8b 08 44 8b 05 5a 06 f7 01 8b 05 08 06 f7 01", "liberty desire influence clamp")
            .uses(&[MIN_LIBERTY_DESIRE_INFLUENCE, MAX_LIBERTY_DESIRE_INFLUENCE]),
        Point::keep(0x4a7ab4usize, "4c 8d 05 35 60 e9 01", "HIGH_LIBERTY_DESIRE define").uses(&[HIGH_LIBERTY_DESIRE]),
        Point::keep(0x4acddfusize, "4c 8d 05 be 0f e9 01", "MIN_LIBERTY_DESIRE define").uses(const { &[MIN_LIBERTY_DESIRE.rva()] }),
        Point::keep(0x4ace6cusize, "4c 8d 05 59 0d e9 01", "MAX_LIBERTY_DESIRE define").uses(const { &[MAX_LIBERTY_DESIRE.rva()] }),
        Point::keep(0x3ccd83usize, "8b 05 c7 0f f7 01 89 44 24 40 4c 8d 44 24 40 48 8d 54 24 48 e8 f4 09 00 00", "embargo_rivals liberty desire")
            .uses(&[EMBARGO_RIVALS_LIBERTY]),
        Point::keep(0x3cce7eusize, "8b 05 d0 0e f7 01 89 44 24 40 4c 8d 44 24 40 48 8d 54 24 48 e8 f9 08 00 00", "support_loyalists liberty desire")
            .uses(&[SUPPORT_LOYALISTS_LIBERTY]),
        Point::keep(0x3ccf77usize, "8b 05 cb 0d f7 01 89 44 24 40 4c 8d 44 24 40 48 8d 54 24 48 e8 00 08 00 00", "send_officers liberty desire")
            .uses(&[SEND_OFFICERS_LIBERTY]),
        Point::keep(0x3cd070usize, "8b 05 d6 0c f7 01 89 44 24 40 4c 8d 44 24 40 48 8d 54 24 48 e8 07 07 00 00", "divert_trade liberty desire")
            .uses(&[DIVERT_TRADE_LIBERTY]),
        // Tributary tribute type: capability check, CSubjectTribute amount /
        // UI block check / localized type name, subject storage and cooldown
        // vector, and the `set_tribute_type` command check and writer tokens.
        Point::keep(CAN_SEND_TRIBUTE, "40 57 48 83 ec 20 80 3d 4f d9 81 01 00 48 8b f9", "subject type can send tribute"),
        Point::keep(TRIBUTE_AMOUNT, "40 53 48 83 ec 20 48 8b da 33 c0 89 02 44 0f b6 49 18", "tribute yearly amount"),
        Point::keep(TRIBUTE_BLOCKED, "4c 8b dc 49 89 5b 10 49 89 6b 20 56 57 41 56 48 83 ec 60", "tribute UI block and reasons"),
        Point::keep(TRIBUTE_TYPE_NAME, "48 89 54 24 10 53 48 83 ec 50 48 8b da 33 d2 89 54 24 20 0f b6 41 18", "tribute type localized name"),
        Point::method(SET_TRIBUTE_VTABLE, 0x40, SET_TRIBUTE_CHECK_RVA, "set_tribute_type command check slot"),
        Point::keep(SET_TRIBUTE_CHECK_RVA, "40 53 48 83 ec 40 80 79 57 00 48 8b d9 0f 84 90 00 00 00", "set_tribute_type command check"),
        Point::keep(0x2bf081usize, "83 b9 44 13 00 00 00 75 06 80 79 26 07 75 63", "set_tribute_type subject exists")
            .uses(&[Country::OWNED_COUNT, tag::REBELS as usize]),
        Point::keep(0x2bee10usize, "b8 c0 35 00 00 c3", "set_tribute_type command token").uses(&[SET_TRIBUTE_COMMAND_TOKEN as usize]),
        Point::keep(
            0x2bf0a6usize,
            "48 8d 05 93 c2 9b 01 c7 44 24 28 65 01 00 00 48 89 44 24 20 48 8b 43 50 48 89 44 24 30 0f b6 43 58 88 44 24 38 c7 44 24 3c 18 fc ff ff",
            "CSubjectTribute layout",
        )
        .uses(&[SUBJECT_TRIBUTE_VTABLE]),
        Point::keep(0x2be387usize, "0f b6 41 58 41 88 86 a6 28 00 00", "country tribute_type field").uses(&[COUNTRY_TRIBUTE_TYPE]),
        Point::keep(
            0xb1be30usize,
            "4c 8b 86 c0 0e 00 00 48 8b 8e b8 0e 00 00 66 90 49 3b c8 74 7a 81 39 bf 35 00 00 75 07 8b 51 04 3b d0 7f 06",
            "country tribute cooldown vector",
        )
        .uses(&[COUNTRY_COOLDOWNS_END, COUNTRY_COOLDOWNS_BEGIN, TRIBUTE_TYPE_TOKEN as usize]),
        Point::keep(0x2bee3dusize, "0f b6 5f 58 ba bf 35 00 00", "set_tribute_type tribute_type token").uses(&[TRIBUTE_TYPE_TOKEN as usize]),
        Point::keep(0x2bee87usize, "ba 18 30 00 00", "set_tribute_type subject_country token").uses(&[SUBJECT_COUNTRY_TOKEN as usize]),
    ]);
    points
}

/// Matches the game's clamp order (`min` wins when `min > max`) without panicking.
pub fn clamp_i32(value: i32, min: i32, max: i32) -> i32 {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}
/// The command releasing a colony: the subject, then its overlord, each
/// under the key the command's writer writes it by, named by the game's own
/// token table.
pub fn release_command(m: &Memory, ctx: &Ctx, subject: Tag) -> GResult<String> {
    let key = |token| commands::type_name(m, token).ok_or_else(|| format!("no token {token:#x}"));
    let (first, second) = (key(SUBJECT_TOKEN)?, key(OVERLORD_TOKEN)?);
    Ok(release_written(&first, &second, subject, ctx.player))
}

pub fn release_written(first: &str, second: &str, subject: Tag, overlord: Tag) -> String {
    write("release_colony", Block::new().tag(first, subject.letters()).tag(second, overlord.letters()))
}
/// The interaction's object, checked by its class.
pub fn object(m: &Memory, i: &Interaction) -> GResult<usize> {
    let object = m.at(i.object);
    if m.ptr(object)? != m.at(i.class) || m.u32(object + 8)? != i.token {
        return Err(format!("the subject interaction {} is not where it was", i.key).into());
    }
    Ok(object)
}

/// Whether the view offers the interaction: the player's country may use it
/// and the subject's type allows it.
pub fn offered(m: &Memory, ctx: &Ctx, subject: Country, object: usize) -> GResult<bool> {
    offered_to(m, ctx.player, subject, object)
}

pub(in crate::domain) fn offered_to(m: &Memory, actor: Tag, subject: Country, object: usize) -> GResult<bool> {
    offered_for_type(m, actor, object, || Ok(SubjectType::from_addr(functions::SUBJECT_TYPE.call(m, [subject.addr()])?)))
}

pub(super) fn offered_for_type(m: &Memory, actor: Tag, object: usize, kind: impl FnOnce() -> GResult<Option<SubjectType>>) -> GResult<bool> {
    if m.call(m.vslot(object, FOR_OVERLORD)?, &[object, actor.0 as usize])? as u8 == 0 {
        return Ok(false);
    }
    let Some(kind) = kind()? else { return Ok(false) };
    Ok(TYPE_ALLOWS.call(m, [kind.addr(), object])? as u8 != 0)
}

/// Whether the interaction goes on with the subject, as the check reads it.
pub fn ongoing(m: &Memory, subject: Country, object: usize) -> GResult<bool> {
    let bit = m.call(m.vslot(object, ONGOING)?, &[object])? as i32;
    if bit <= 0 {
        return Ok(false);
    }
    let word = subject.read_at::<u32>(m, ONGOING_BITS + (bit as usize >> 5) * 4)?;
    Ok(word >> (bit & 31) & 1 == 1)
}

/// The `subject` command that carries out the interaction, or stops it; the
/// province, when there is one, is its `index`.
pub fn command(ctx: &Ctx, subject: Tag, i: &Interaction, stop: bool, third_party: Option<Tag>, province: Option<u32>) -> String {
    let mut block = Block::new().tag("overlord", ctx.player.letters()).tag("subject", subject.letters());
    if let Some(third) = third_party {
        block = block.tag("third_party", third.letters());
    }
    if stop {
        block = block.word("cancel", "yes");
    }
    block = block.word("interaction", i.token);
    if let Some(province) = province {
        block = block.word("index", province);
    }
    commands::write("subject", block)
}
/// Whether `subject`'s country exists (`OWNED_COUNT != 0` or special tag 7, as
/// `0x2bf050` and `0xf59660` require) and its subject type supports tribute
/// under the active DLCs.
pub fn can_send_tribute(m: &Memory, subject: Tag, country: Country) -> GResult<bool> {
    if country.owned_count(m)? == 0 && subject.kind() != tag::REBELS {
        return Ok(false);
    }
    let kind = functions::SUBJECT_TYPE.call(m, [country.addr()])?;
    Ok(kind != 0 && CAN_SEND_TRIBUTE.call(m, [kind])? as u8 != 0)
}
/// Written form of `set_tribute_type`, matching `0x2bee20`.
pub fn set_tribute_written(subject: Tag, tribute_type: TributeType) -> String {
    write("set_tribute_type", Block::new().word("tribute_type", tribute_code(tribute_type)).tag("subject_country", subject.letters()))
}
