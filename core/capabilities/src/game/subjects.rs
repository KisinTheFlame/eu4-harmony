//! Subjects: the interactions the subjects view offers the player toward one
//! of the player's subjects, and carrying one out (docs/game/countries/subjects.md).
//!
//! The game has a fixed set of interactions, each a static object of a class
//! of its own, whose number is the token of its key. One is carried out by the
//! game's `subject` command, which names the overlord, the subject and the
//! interaction; its check asks the interaction's own conditions, which write
//! their reasons as the view's tooltip shows them. The framework writes that
//! command, has the game read it, asks its checks, and posts it through the
//! command layer.
use eu4_harmony_core_world::domain::ReadDefine;
use eu4_harmony_core_world::domain::foreign::subjects::*;

use super::{action, commands, countries, country, fail, modifiers, with_state, Country, Ctx, GResult, Session, Status, Tag};
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::campaign::functions;
use eu4_harmony_core_native::points::Point;
use eu4_harmony_core_native::game_text;
use eu4_harmony_core_world::domain::{MAX_LIBERTY_DESIRE, MIN_LIBERTY_DESIRE};
use eu4_harmony_remote::{
    choices::Choice,
    subjects::{args, SubjectInteraction as Listed, SubjectLibertyDesire, SubjectTributeOption, SubjectTributeOptions, TributeType},
    Date, ProvinceId,
};

// Shared query points are registered once by the world domain.
pub fn points() -> Vec<Point> {
    Vec::new()
}


/// Live liberty desire of one of the player's subjects, computed through the
/// game's own `0x3ca1a0` and clamped with its `MIN_LIBERTY_DESIRE`,
/// `MAX_LIBERTY_DESIRE` and `HIGH_LIBERTY_DESIRE` defines.
pub fn liberty_desire(Session { m, ctx, .. }: Session, args::LibertyDesire { subject }: args::LibertyDesire) -> GResult<SubjectLibertyDesire> {
    let subject = countries::named(m, &ctx, subject)?;
    let country = subject_of(m, &ctx, subject)?;
    let values = modifiers::values(m, country.addr())?;
    let mut raw = 0i32;
    let out = &mut raw as *mut i32 as usize;
    if LIBERTY_DESIRE.call(m, [country.addr(), out, values, 0, 0, 0])? != out {
        return Err("liberty desire getter returned an unexpected pointer".to_string().into());
    }
    let min = MIN_LIBERTY_DESIRE.read(m)?;
    let max = MAX_LIBERTY_DESIRE.read(m)?;
    let disloyal_at = m.i32(m.at(HIGH_LIBERTY_DESIRE))?;
    let liberty_desire = clamp_i32(raw, min, max);
    Ok(SubjectLibertyDesire { liberty_desire, raw, disloyal_at, disloyal: liberty_desire >= disloyal_at })
}

/// The immediate change to a subject's raw liberty desire if `i` is toggled
/// now (negative when cancelling an active interaction), matching `0x3ca1a0`.
fn liberty_desire_change(m: &Memory, i: &Interaction, active: bool) -> GResult<Option<i32>> {
    let Some(define) = i.liberty_desire_define else {
        return Ok(None);
    };
    let min = m.i32(m.at(MIN_LIBERTY_DESIRE_INFLUENCE))?;
    let max = m.i32(m.at(MAX_LIBERTY_DESIRE_INFLUENCE))?;
    let effect = clamp_i32(m.i32(m.at(define))?, min, max);
    Ok(Some(if active { effect.saturating_neg() } else { effect }))
}

/// The interactions the game has for the player toward `subject`: those
/// the player's country may use at all and the subject's type allows.
pub fn options(Session { m, ctx, .. }: Session, args::Options { subject }: args::Options) -> GResult<Vec<Listed>> {
    let subject = countries::named(m, &ctx, subject)?;
    let country = subject_of(m, &ctx, subject)?;
    let mut listed = Vec::new();
    for i in INTERACTIONS {
        let object = object(m, i)?;
        if !offered(m, &ctx, country, object)? {
            continue;
        }
        let active = ongoing(m, country, object)?;
        let text = command(&ctx, subject, i, active, None, None);
        let (can, reasons) = judge(&text)?;
        let name = game_text::plain(&game_string::written(m, |s| m.call(m.vslot(object, NAME)?, &[object, s]))?.1).trim().to_string();
        let choice = if can { Choice::can(Vec::new()) } else { Choice::cannot(reasons, Vec::new()) };
        let liberty_desire_change = liberty_desire_change(m, i, active)?;
        listed.push(Listed { interaction: i.key.into(), name, active, liberty_desire_change, choice });
    }
    if let Some(choice) = release_choice(m, &ctx, subject, country)? {
        let name = super::content::name(m, "SUBJECT_RELEASE_COLONY")?;
        listed.push(Listed { interaction: RELEASE_COLONY.into(), name, active: false, liberty_desire_change: None, choice });
    }
    Ok(listed)
}

/// Whether the player can release `subject`, the country at `country`, as
/// the view's button lets it; none when its subject type is not one the
/// view offers to release.
fn release_choice(m: &Memory, ctx: &Ctx, subject: Tag, country: Country) -> GResult<Option<Choice>> {
    let kind = functions::SUBJECT_TYPE.call(m, [country.addr()])?;
    if kind == 0 || m.u8(kind + CAN_RELEASE_AND_PLAY)? == 0 {
        return Ok(None);
    }
    let (may, reasons) = super::content::checked(m, |text| Ok(MAY_RELEASE.call(m, [ctx.country.addr(), text])?))?;
    if !may {
        return Ok(Some(Choice::cannot(reasons, Vec::new())));
    }
    let allowed = commands::with_command(&release_command(m, ctx, subject)?, |m, command| Ok(RELEASE_CHECK.call(m, [command])? as u8 != 0));
    match allowed.map_err(|refused| action::refused(refused, RELEASE))? {
        true => Ok(Some(Choice::can(Vec::new()))),
        false => Ok(Some(Choice::cannot(Vec::new(), Vec::new()))),
    }
}

/// Carries out `interaction` with `subject`, or stops it while it goes on, as
/// the subjects view's button does: [`Status::InvalidArgument`] for a key the
/// game has no interaction for; [`Status::Rejected`] when the player's
/// country may not use it, the subject's type does not allow it, or its
/// conditions do not hold, with the reasons. `province` is the one the
/// interaction's window has the player pick, written as the command's `index`.
pub fn interact(Session { m, ctx, commands, .. }: Session, args::Interact { subject, interaction, third_party, province }: args::Interact) -> GResult<()> {
    let subject = countries::named(m, &ctx, subject)?;
    let third_party = third_party.map(|third| countries::named(m, &ctx, third)).transpose()?;
    let province = province.map(|ProvinceId(id)| id);
    let country = subject_of(m, &ctx, subject)?;
    if interaction == RELEASE_COLONY {
        let Some(choice) = release_choice(m, &ctx, subject, country)? else {
            return fail(Status::Rejected, format!("the game does not offer releasing {} as a free nation", letters(subject)));
        };
        return action::carry_out(commands, &choice, RELEASE, || release_command(m, &ctx, subject));
    }
    let Some(i) = INTERACTIONS.iter().find(|i| i.key == interaction) else {
        return fail(Status::InvalidArgument, format!("the game has no subject interaction {interaction}; subject.options lists them"));
    };
    if let Some(id) = province {
        if id == 0 {
            return Err(eu4_harmony_remote::checks::provinces::not_found(0).into());
        }
        with_state(|s| s.geography.province_address(m, &ctx, id))?;
    }
    let object = object(m, i)?;
    if !offered(m, &ctx, country, object)? {
        return fail(Status::Rejected, format!("the game does not offer {interaction} toward {}", letters(subject)));
    }
    let text = command(&ctx, subject, i, ongoing(m, country, object)?, third_party, province);
    let (can, reasons) = judge(&text)?;
    if !can {
        return Err(action::not_allowed(USE, &reasons));
    }
    action::post(commands, &text, USE)
}

/// What the player does with an interaction, as its refusals say.
const USE: &str = "use this interaction";

/// The country of `subject`, one of the player's subjects.
fn subject_of(m: &Memory, ctx: &Ctx, subject: Tag) -> GResult<Country> {
    let at = country(m, ctx, subject)?;
    let overlord = at.overlord(m)?;
    if !overlord.valid() || overlord.index() != ctx.player.index() {
        return fail(Status::Rejected, format!("{} is not a subject of the player's", letters(subject)));
    }
    Ok(at)
}

/// Whether the command's check of the interaction lets the player, and its
/// reasons when not, as the view's tooltip gives them.
fn judge(text: &str) -> GResult<(bool, Vec<String>)> {
    let judged = commands::with_command(text, |m, command| {
        if CHECK.call(m, [command, 0])? as u8 != 0 {
            return Ok((true, Vec::new()));
        }
        let said = game_string::written(m, |s| CHECK.call(m, [command, s]))?.1;
        Ok((false, super::diplomacy::reasons_said(&said)))
    });
    judged.map_err(|refused| action::refused(refused, USE))
}

fn letters(tag: Tag) -> String {
    String::from_utf8_lossy(&tag.letters()).into_owned()
}

/// Plain Unicode reason lines from `0xb1bcc0` (preserving both bulleted
/// lines like `ZERO_TRIBUTE`/`CHANGE_TRIBUTE_COOLDOWN` and unbulleted follow-up
/// lines like `TRIBUTE_NOT_ENOUGH_DEV`).
///
/// `0x14bb940` prefixes bulleted reasons with `§R- ` even when `0xb1b520`
/// (`TRIBUTE_NOT_ENOUGH_DEV`) omitted a trailing newline, so we split on that
/// color-coded bullet marker before stripping `§` codes and then strip bullets
/// with [`super::unbulleted`].
fn tribute_reason_lines(text: &[u8]) -> Vec<String> {
    let decoded = game_text::to_utf8(text).replace("§R- ", "\n§R- ").replace("§R－", "\n§R－");
    game_text::plain(&game_text::from_str(&decoded))
        .lines()
        .map(|line| super::unbulleted(line).trim_end())
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

/// Active one-month tribute change cooldown expiry date on `country`, if any,
/// scanning past expired `0x35bf` entries to match `0xb1bcc0` and `0xf59660`.
fn tribute_cooldown_until(m: &Memory, country: Country, today: i32) -> GResult<Option<Date>> {
    const MAX_COOLDOWN_ENTRIES: usize = 4096;
    let begin = country.read_at::<usize>(m, COUNTRY_COOLDOWNS_BEGIN)?;
    let end = country.read_at::<usize>(m, COUNTRY_COOLDOWNS_END)?;
    if begin == 0 && end == 0 {
        return Ok(None);
    }
    if begin == 0 {
        return Err("null cooldown vector with non-null end".to_string().into());
    }
    let count = eu4_harmony_core_native::containers::span(begin, end, 8, MAX_COOLDOWN_ENTRIES)?;
    for idx in 0..count {
        let entry = begin + idx * 8;
        if m.u32(entry)? == TRIBUTE_TYPE_TOKEN {
            let expiry = m.i32(entry + 4)?;
            if expiry > today {
                return Ok(Some(Date(expiry)));
            }
        }
    }
    Ok(None)
}

/// Computes estimated yearly tribute amount (integer thousandths) and UI
/// availability/reasons for switching `subject` to `kind`.
fn evaluate_tribute_choice(m: &Memory, tribute: &SubjectTribute, kind: TributeType, active: bool) -> GResult<(i32, Choice)> {
    let tribute_ptr = tribute as *const SubjectTribute as usize;
    let mut amount = 0i32;
    let out = &mut amount as *mut i32 as usize;
    if TRIBUTE_AMOUNT.call(m, [tribute_ptr, out])? != out {
        return Err("tribute amount getter returned an unexpected pointer".to_string().into());
    }
    if active {
        return Ok((amount, Choice::cannot(Vec::new(), Vec::new())));
    }
    let ui_blocked = TRIBUTE_BLOCKED.call(m, [tribute_ptr, 0])? as u8 != 0;
    let zero_blocked = kind != TributeType::None && amount < 1;
    if !ui_blocked && !zero_blocked {
        return Ok((amount, Choice::can(Vec::new())));
    }
    let mut reasons = if ui_blocked {
        let said = game_string::written(m, |s| TRIBUTE_BLOCKED.call(m, [tribute_ptr, s]))?.1;
        tribute_reason_lines(&said)
    } else {
        Vec::new()
    };
    if zero_blocked && reasons.is_empty() {
        let fallback = super::content::name(m, "ZERO_TRIBUTE").unwrap_or_else(|_| "Amount too small".into());
        if !fallback.is_empty() {
            reasons.push(fallback);
        }
    }
    Ok((amount, Choice::cannot(reasons, Vec::new())))
}

/// Tribute state and available tribute types for one of the player's subjects.
pub fn tribute_options(Session { m, ctx, .. }: Session, args::TributeOptions { subject }: args::TributeOptions) -> GResult<SubjectTributeOptions> {
    let subject = countries::named(m, &ctx, subject)?;
    let country = subject_of(m, &ctx, subject)?;
    if !can_send_tribute(m, subject, country)? {
        return Ok(SubjectTributeOptions { can_send_tribute: false, current: None, cooldown_until: None, options: Vec::new() });
    }
    let current = tribute_from_code(country.read_at::<u8>(m, COUNTRY_TRIBUTE_TYPE)?);
    let cooldown_until = tribute_cooldown_until(m, country, ctx.date)?;
    let mut options = Vec::with_capacity(TributeType::ALL.len());
    for kind in TributeType::ALL {
        let active = current == Some(kind);
        let tribute = SubjectTribute::new(m, subject, kind);
        let (amount, choice) = evaluate_tribute_choice(m, &tribute, kind, active)?;
        let tribute_ptr = &tribute as *const SubjectTribute as usize;
        let name = game_text::plain(&game_string::written(m, |s| TRIBUTE_TYPE_NAME.call(m, [tribute_ptr, s]))?.1).trim().to_string();
        options.push(SubjectTributeOption { tribute_type: kind, name, active, amount, choice });
    }
    Ok(SubjectTributeOptions { can_send_tribute: true, current, cooldown_until, options })
}

/// Changes the tribute type demanded from one of the player's tributary
/// subjects, enforcing the subjects view's checks (including the 1-month
/// cooldown) before posting `set_tribute_type` (whose own check `0x2bf050`
/// also runs inside the command layer).
pub fn set_tribute(Session { m, ctx, commands, .. }: Session, args::SetTribute { subject, tribute_type }: args::SetTribute) -> GResult<()> {
    let subject = countries::named(m, &ctx, subject)?;
    let country = subject_of(m, &ctx, subject)?;
    if !can_send_tribute(m, subject, country)? {
        return fail(Status::Rejected, format!("{} cannot send tribute", letters(subject)));
    }
    let current = tribute_from_code(country.read_at::<u8>(m, COUNTRY_TRIBUTE_TYPE)?);
    if current == Some(tribute_type) {
        let msg = if tribute_type == TributeType::None {
            format!("{} already sends no tribute", letters(subject))
        } else {
            format!("{} already pays {} tribute", letters(subject), tribute_type.as_str())
        };
        return fail(Status::Rejected, msg);
    }
    let tribute = SubjectTribute::new(m, subject, tribute_type);
    let (_, choice) = evaluate_tribute_choice(m, &tribute, tribute_type, false)?;
    action::carry_out(commands, &choice, SET_TRIBUTE, || Ok(set_tribute_written(subject, tribute_type)))
}

crate::catalogue::bind! {
    eu4_harmony_remote::subjects: SubjectRequest => SubjectAnswer;
    LibertyDesire => liberty_desire;
    Options => options;
    Interact => interact;
    TributeOptions => tribute_options;
    SetTribute => set_tribute;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_game::buffers::game_tag;

    #[test]
    fn releasing_a_colony_names_the_subject_then_its_overlord_by_the_tokens_names() {
        assert_eq!(release_written("from", "to", game_tag(b"C08", 2), game_tag(b"POR", 1)), r#"release_colony={ from="C08" to="POR" }"#);
    }

    #[test]
    fn the_command_names_both_countries_and_the_interaction_s_number() {
        let ctx = Ctx {
            world: crate::game::NativeWorld::new(eu4_harmony_core_native::layout::DUMMY_ADDR),
            date: 0,
            player: game_tag(b"TUR", 1),
            country: Country::new(eu4_harmony_core_native::layout::DUMMY_ADDR),
            countries: crate::game::CountryTable::new(eu4_harmony_core_native::layout::DUMMY_ADDR),
        };
        let scutage = INTERACTIONS.iter().find(|i| i.key == "scutage").unwrap();
        assert_eq!(command(&ctx, game_tag(b"SER", 2), scutage, false, None, None), "subject={ overlord=\"TUR\" subject=\"SER\" interaction=12767 }");
        assert_eq!(
            command(&ctx, game_tag(b"SER", 2), scutage, true, Some(game_tag(b"BYZ", 3)), None),
            "subject={ overlord=\"TUR\" subject=\"SER\" third_party=\"BYZ\" cancel=yes interaction=12767 }"
        );
        let grant = INTERACTIONS.iter().find(|i| i.key == "grant_province").unwrap();
        assert_eq!(
            command(&ctx, game_tag(b"SER", 2), grant, false, None, Some(149)),
            format!("subject={{ overlord=\"TUR\" subject=\"SER\" interaction={} index=149 }}", grant.token)
        );
    }

    mod through_the_layer {
        use crate::game::As;
        use super::super::*;
        use crate::fake_game::buffers::{game_tag, tur, wal};
        use eu4_harmony_remote::CountryTag;

        use crate::game::{
            buffers::{self, Image, Object},
            commands::record,
            Caller, Fail,
        };

        extern "C" fn not_for_the_overlord(_: usize, _: usize) -> usize {
            0
        }

        fn ser() -> Tag {
            game_tag(b"SER", 2)
        }

        extern "C" fn stub_modifiers(at: usize) -> usize {
            at
        }

        extern "C" fn stub_liberty_desire(_country: usize, out: *mut i32, _values: usize, _text: usize, _indent: usize, _invert: usize) -> usize {
            unsafe {
                *out = STUB_RAW_LD.with(|c| c.get());
            }
            out as usize
        }

        thread_local! {
            static STUB_RAW_LD: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
        }

        /// Turkey, its subject Serbia and Wallachia, a country of its own,
        /// with every interaction where the game keeps it, none for the
        /// player's country. Runs `action` over Turkey's session.
        fn turkey(action: impl FnOnce(Session) -> GResult<()>) -> GResult<()> {
            let image = Image::new();
            let m = image.memory();
            for i in INTERACTIONS {
                image
                    .u64(i.object, m.at(i.class) as u64)
                    .i32(i.object + 8, i.token as i32)
                    .u64(i.class + FOR_OVERLORD, not_for_the_overlord as *const () as u64);
            }
            image
                .function(modifiers::OF_COUNTRY.rva(), stub_modifiers as *const ())
                .function(LIBERTY_DESIRE.rva(), stub_liberty_desire as *const ())
                .i32(HIGH_LIBERTY_DESIRE, 50_000)
                .i32(MIN_LIBERTY_DESIRE.rva(), 0)
                .i32(MAX_LIBERTY_DESIRE.rva(), 100_000)
                .i32(MIN_LIBERTY_DESIRE_INFLUENCE, -100_000)
                .i32(MAX_LIBERTY_DESIRE_INFLUENCE, 100_000_000)
                .i32(EMBARGO_RIVALS_LIBERTY, 5_000)
                .i32(SUPPORT_LOYALISTS_LIBERTY, -20_000)
                .i32(SEND_OFFICERS_LIBERTY, -10_000)
                .i32(DIVERT_TRADE_LIBERTY, 30_000);
            let size = (OVERLORD_VALID + 1).max(Country::MODIFIERS + 16);
            let (turkey, wallachia) = (Object::country(tur(), size), Object::country(wal(), size));
            let serbia = Object::country(ser(), size).u64(Country::OVERLORD, tur().0);
            let countries = Object::countries(&[&turkey, &serbia, &wallachia]);
            let manager = image.country_manager(&countries);
            let result = action(buffers::session(m, 0, tur(), turkey.at(), countries.at(), Caller::Remote(As::Player)));
            drop((turkey, serbia, wallachia, countries, manager, image));
            result
        }

        fn refused<T>(result: GResult<T>) -> (Status, String) {
            let Err(Fail { status, message }) = result else { panic!("expected refusal") };
            (status, message)
        }

        #[test]
        fn liberty_desire_clamps_raw_and_checks_disloyalty_threshold() {
            let read = |raw: i32| {
                STUB_RAW_LD.with(|c| c.set(raw));
                let mut got = None;
                turkey(|s| {
                    got = Some(super::super::liberty_desire(s, args::LibertyDesire { subject: CountryTag(*b"SER") })?);
                    Ok(())
                })
                .unwrap();
                got.unwrap()
            };
            assert_eq!(read(-15_000), SubjectLibertyDesire { liberty_desire: 0, raw: -15_000, disloyal_at: 50_000, disloyal: false });
            assert_eq!(read(49_999), SubjectLibertyDesire { liberty_desire: 49_999, raw: 49_999, disloyal_at: 50_000, disloyal: false });
            assert_eq!(read(50_000), SubjectLibertyDesire { liberty_desire: 50_000, raw: 50_000, disloyal_at: 50_000, disloyal: true });
            assert_eq!(read(135_000), SubjectLibertyDesire { liberty_desire: 100_000, raw: 135_000, disloyal_at: 50_000, disloyal: true });

            let mut not_subject = None;
            let mut missing = None;
            turkey(|s| {
                not_subject = Some(refused(super::super::liberty_desire(s, args::LibertyDesire { subject: CountryTag(*b"WAL") })));
                missing = Some(refused(super::super::liberty_desire(s, args::LibertyDesire { subject: CountryTag(*b"QQQ") })));
                Ok(())
            })
            .unwrap();
            assert_eq!(not_subject.unwrap(), (Status::Rejected, "WAL is not a subject of the player's".into()));
            assert_eq!(missing.unwrap().0, Status::NotFound);
        }

        #[test]
        fn liberty_desire_change_reads_clamped_defines_and_flips_sign_when_active() {
            let image = Image::new();
            image
                .i32(MIN_LIBERTY_DESIRE_INFLUENCE, -100_000)
                .i32(MAX_LIBERTY_DESIRE_INFLUENCE, 40_000)
                .i32(EMBARGO_RIVALS_LIBERTY, 5_000)
                .i32(SUPPORT_LOYALISTS_LIBERTY, -20_000)
                .i32(SEND_OFFICERS_LIBERTY, -10_000)
                .i32(DIVERT_TRADE_LIBERTY, 55_000);
            let m = image.memory();
            let find = |key: &str| INTERACTIONS.iter().find(|i| i.key == key).unwrap();
            assert_eq!(super::super::liberty_desire_change(m, find("embargo_rivals"), false).unwrap(), Some(5_000));
            assert_eq!(super::super::liberty_desire_change(m, find("embargo_rivals"), true).unwrap(), Some(-5_000));
            assert_eq!(super::super::liberty_desire_change(m, find("support_loyalists"), false).unwrap(), Some(-20_000));
            assert_eq!(super::super::liberty_desire_change(m, find("support_loyalists"), true).unwrap(), Some(20_000));
            assert_eq!(super::super::liberty_desire_change(m, find("send_officers"), false).unwrap(), Some(-10_000));
            assert_eq!(super::super::liberty_desire_change(m, find("divert_trade"), false).unwrap(), Some(40_000));
            assert_eq!(super::super::liberty_desire_change(m, find("divert_trade"), true).unwrap(), Some(-40_000));
            assert_eq!(super::super::liberty_desire_change(m, find("scutage"), false).unwrap(), None);
        }

        #[test]
        fn an_interaction_is_one_of_the_game_s_with_a_subject_of_the_player_s_that_the_game_offers() {
            let interact = |subject: &[u8; 3], interaction: &str, third: Option<&[u8; 3]>, province: Option<u32>| {
                let asked = args::Interact {
                    subject: CountryTag(*subject),
                    interaction: interaction.into(),
                    third_party: third.map(|t| CountryTag(*t)),
                    province: province.map(ProvinceId),
                };
                refused(turkey(|s| super::super::interact(s, asked)))
            };
            assert_eq!(interact(b"WAL", "scutage", None, None), (Status::Rejected, "WAL is not a subject of the player's".into()));
            assert_eq!(
                interact(b"SER", "tribute", None, None),
                (Status::InvalidArgument, "the game has no subject interaction tribute; subject.options lists them".into())
            );
            assert_eq!(interact(b"SER", "scutage", Some(b"HUN"), None).0, Status::NotFound);
            assert_eq!(interact(b"QQQ", "scutage", None, None).0, Status::NotFound);
            assert_eq!(interact(b"SER", "grant_province", None, Some(0)).0, Status::NotFound);
            assert_eq!(interact(b"SER", "scutage", None, None), (Status::Rejected, "the game does not offer scutage toward SER".into()));
            assert!(record::posted().is_empty());
        }

        thread_local! {
            static STUB_CAN_TRIBUTE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
            static STUB_ON_COOLDOWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
            static STUB_UI_ZERO_CHECK: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
            static STUB_MIL_AMOUNT: std::cell::Cell<i32> = const { std::cell::Cell::new(1_000) };
        }

        extern "C" fn stub_subject_type(_country: usize) -> usize {
            0x1234
        }

        extern "C" fn stub_can_send_tribute(_kind: usize) -> usize {
            usize::from(STUB_CAN_TRIBUTE.with(|c| c.get()))
        }

        extern "C" fn stub_tribute_amount(tribute: *const SubjectTribute, out: *mut i32) -> usize {
            let code = unsafe { (*tribute).tribute_type };
            let amount = match code {
                0 => 0,       // none
                1 => 2_000,   // cash: 2 ducats
                2 => 0,       // adm: too small
                3 => 1_000,   // dip: 1 point
                4 => STUB_MIL_AMOUNT.with(|c| c.get()),
                5 => 300_000, // manpower
                _ => 0,
            };
            unsafe { *out = amount };
            out as usize
        }

        extern "C" fn stub_tribute_blocked(tribute: *const SubjectTribute, out: usize) -> usize {
            let code = unsafe { (*tribute).tribute_type };
            let mut blocked = false;
            if code == 2 && STUB_UI_ZERO_CHECK.with(|c| c.get()) {
                blocked = true;
                if out != 0 {
                    unsafe {
                        let raw = game_text::from_str("§R- Amount too small§!\nIn order to give 1 ADM, needs 34 total Development (Currently 5).");
                        buffers::write_reason(out, &raw);
                    }
                }
            }
            if STUB_ON_COOLDOWN.with(|c| c.get()) {
                blocked = true;
                if out != 0 {
                    unsafe {
                        let raw = game_text::from_str("§R- You can only change Tribute once every month.§!\n");
                        buffers::write_reason(out, &raw);
                    }
                }
            }
            usize::from(blocked)
        }

        extern "C" fn stub_tribute_name(tribute: *const SubjectTribute, out: usize) -> usize {
            let code = unsafe { (*tribute).tribute_type };
            let label: &[u8] = match code {
                0 => b"Nothing",
                1 => b"Ducats",
                2 => b"Administrative Power",
                3 => b"Diplomatic Power",
                4 => b"Military Power",
                5 => b"Manpower",
                _ => b"",
            };
            unsafe { buffers::write_reason(out, label) };
            out
        }

        struct TributeFixture<'a> {
            can_tribute: bool,
            owned_count: i32,
            current: u8,
            today: i32,
            cooldowns: &'a [(u32, i32)],
            ui_zero_check: bool,
            mil_amount: i32,
        }

        fn with_tributary_fixture(cfg: TributeFixture<'_>, action: impl FnOnce(Session) -> GResult<()>) -> GResult<()> {
            STUB_CAN_TRIBUTE.with(|c| c.set(cfg.can_tribute));
            STUB_ON_COOLDOWN.with(|c| c.set(cfg.cooldowns.iter().any(|&(tok, exp)| tok == TRIBUTE_TYPE_TOKEN && exp > cfg.today)));
            STUB_UI_ZERO_CHECK.with(|c| c.set(cfg.ui_zero_check));
            STUB_MIL_AMOUNT.with(|c| c.set(cfg.mil_amount));
            let image = Image::new();
            image
                .strings()
                .function(functions::SUBJECT_TYPE.rva(), stub_subject_type as *const ())
                .function(CAN_SEND_TRIBUTE.rva(), stub_can_send_tribute as *const ())
                .function(TRIBUTE_AMOUNT.rva(), stub_tribute_amount as *const ())
                .function(TRIBUTE_BLOCKED.rva(), stub_tribute_blocked as *const ())
                .function(TRIBUTE_TYPE_NAME.rva(), stub_tribute_name as *const ());
            let m = image.memory();
            let size = (COUNTRY_TRIBUTE_TYPE + 16).max(OVERLORD_VALID + 1).max(Country::OWNED_COUNT + 4);
            let mut cooldown_buf = Vec::with_capacity(cfg.cooldowns.len() * 8);
            for &(token, expiry) in cfg.cooldowns {
                cooldown_buf.extend_from_slice(&token.to_le_bytes());
                cooldown_buf.extend_from_slice(&expiry.to_le_bytes());
            }
            let (turkey, wallachia) = (Object::country(tur(), size), Object::country(wal(), size));
            let mut serbia = Object::country(ser(), size)
                .u64(Country::OVERLORD, tur().0)
                .i32(Country::OWNED_COUNT, cfg.owned_count)
                .u8(COUNTRY_TRIBUTE_TYPE, cfg.current);
            if !cooldown_buf.is_empty() {
                let ptr = cooldown_buf.as_ptr() as usize;
                serbia = serbia
                    .u64(COUNTRY_COOLDOWNS_BEGIN, ptr as u64)
                    .u64(COUNTRY_COOLDOWNS_END, (ptr + cooldown_buf.len()) as u64);
            }
            let countries = Object::countries(&[&turkey, &serbia, &wallachia]);
            let manager = image.country_manager(&countries);
            let mut session = buffers::session(m, 0, tur(), turkey.at(), countries.at(), Caller::Remote(As::Player));
            session.ctx.date = cfg.today;
            let result = action(session);
            drop((turkey, serbia, wallachia, countries, manager, image, cooldown_buf));
            result
        }

        fn with_tributary(
            can_tribute: bool,
            current: u8,
            today: i32,
            cooldown_expiry: Option<i32>,
            action: impl FnOnce(Session) -> GResult<()>,
        ) -> GResult<()> {
            let entries: Vec<(u32, i32)> = cooldown_expiry.map(|exp| vec![(TRIBUTE_TYPE_TOKEN, exp)]).unwrap_or_default();
            with_tributary_fixture(
                TributeFixture { can_tribute, owned_count: 5, current, today, cooldowns: &entries, ui_zero_check: true, mil_amount: 1_000 },
                action,
            )
        }

        #[test]
        fn tribute_reason_lines_splits_color_bullets_and_strips_cjk_bullets() {
            // English: TRIBUTE_NOT_ENOUGH_DEV without trailing newline followed by §R- cooldown.
            let en = game_text::from_str(
                "§R- Amount too small§!\nIn order to give 1 adm, needs 34 total Development (Currently 5).§R- You can only change Tribute once every month.§!\n",
            );
            assert_eq!(
                tribute_reason_lines(&en),
                [
                    "Amount too small",
                    "In order to give 1 adm, needs 34 total Development (Currently 5).",
                    "You can only change Tribute once every month.",
                ]
            );
            // CJK ending with `）` (no period) and nested `- －` / `•` bullets.
            let zh = game_text::from_str(
                "§R- －数额过小§!\n需要 34 总发展度（当前 5）§R- • 每月只能更改一次贡品§!\n",
            );
            assert_eq!(tribute_reason_lines(&zh), ["数额过小", "需要 34 总发展度（当前 5）", "每月只能更改一次贡品"]);
        }

        #[test]
        fn tribute_options_reports_non_tributary_and_tributary_states_and_reasons() {
            let mut non_trib = None;
            with_tributary(false, 6, 100, None, |s| {
                non_trib = Some(super::super::tribute_options(s, args::TributeOptions { subject: CountryTag(*b"SER") })?);
                Ok(())
            })
            .unwrap();
            assert_eq!(non_trib.unwrap(), SubjectTributeOptions { can_send_tribute: false, current: None, cooldown_until: None, options: Vec::new() });

            // 0-province subject is treated as unable to send tribute (matches 0x2bf050).
            let mut landless = None;
            with_tributary_fixture(
                TributeFixture { can_tribute: true, owned_count: 0, current: 1, today: 100, cooldowns: &[], ui_zero_check: true, mil_amount: 1_000 },
                |s| {
                    landless = Some(super::super::tribute_options(s, args::TributeOptions { subject: CountryTag(*b"SER") })?);
                    Ok(())
                },
            )
            .unwrap();
            assert!(!landless.unwrap().can_send_tribute);

            let mut trib = None;
            with_tributary(true, 1, 100, None, |s| {
                trib = Some(super::super::tribute_options(s, args::TributeOptions { subject: CountryTag(*b"SER") })?);
                Ok(())
            })
            .unwrap();
            let trib = trib.unwrap();
            assert!(trib.can_send_tribute);
            assert_eq!(trib.current, Some(TributeType::Cash));
            assert_eq!(trib.cooldown_until, None);
            assert_eq!(trib.options.len(), 6);
            // Cash is active -> cannot re-select.
            assert!(trib.options[1].active && !trib.options[1].choice.can && trib.options[1].amount == 2_000);
            // Adm is 0 -> blocked with both bulleted and unbulleted reason lines preserved.
            assert!(!trib.options[2].choice.can && trib.options[2].amount == 0);
            assert_eq!(trib.options[2].choice.reasons, ["Amount too small", "In order to give 1 ADM, needs 34 total Development (Currently 5)."]);
            // Dip and None are allowed.
            assert!(trib.options[0].choice.can && trib.options[3].choice.can && trib.options[3].amount == 1_000);

            // Cooldown boundary: expiry == today is NOT active.
            let mut boundary = None;
            with_tributary(true, 1, 100, Some(100), |s| {
                boundary = Some(super::super::tribute_options(s, args::TributeOptions { subject: CountryTag(*b"SER") })?);
                Ok(())
            })
            .unwrap();
            assert_eq!(boundary.as_ref().unwrap().cooldown_until, None);
            assert!(boundary.unwrap().options[0].choice.can);

            // Multiple cooldown entries: other tokens + expired 0x35bf ahead of active 0x35bf.
            let mut multi = None;
            with_tributary_fixture(
                TributeFixture {
                    can_tribute: true,
                    owned_count: 5,
                    current: 1,
                    today: 100,
                    cooldowns: &[(0x1234, 999), (TRIBUTE_TYPE_TOKEN, 90), (TRIBUTE_TYPE_TOKEN, 150), (0x5678, 200)],
                    ui_zero_check: true,
                    mil_amount: 1_000,
                },
                |s| {
                    multi = Some(super::super::tribute_options(s, args::TributeOptions { subject: CountryTag(*b"SER") })?);
                    Ok(())
                },
            )
            .unwrap();
            let multi = multi.unwrap();
            assert_eq!(multi.cooldown_until, Some(Date(150)));
            assert!(!multi.options[0].choice.can);
            assert_eq!(multi.options[0].choice.reasons, ["You can only change Tribute once every month."]);

            // Unset sentinel (6): current is None, no option is active.
            let mut unset = None;
            with_tributary(true, 6, 100, None, |s| {
                unset = Some(super::super::tribute_options(s, args::TributeOptions { subject: CountryTag(*b"SER") })?);
                Ok(())
            })
            .unwrap();
            let unset = unset.unwrap();
            assert_eq!(unset.current, None);
            assert!(unset.options.iter().all(|o| !o.active));

            // zero_blocked && !ui_blocked fallback (e.g. negative amount or world+0x7484 == 0).
            let mut neg = None;
            with_tributary_fixture(
                TributeFixture { can_tribute: true, owned_count: 5, current: 1, today: 100, cooldowns: &[], ui_zero_check: false, mil_amount: -1_000 },
                |s| {
                    neg = Some(super::super::tribute_options(s, args::TributeOptions { subject: CountryTag(*b"SER") })?);
                    Ok(())
                },
            )
            .unwrap();
            let neg = neg.unwrap();
            assert!(!neg.options[2].choice.can && !neg.options[2].choice.reasons.is_empty());
            assert!(!neg.options[4].choice.can && neg.options[4].amount == -1_000 && !neg.options[4].choice.reasons.is_empty());
        }

        #[test]
        fn set_tribute_enforces_checks_and_posts_set_tribute_type_command() {
            assert_eq!(
                set_tribute_written(game_tag(b"KOR", 4), TributeType::Adm),
                r#"set_tribute_type={ tribute_type=2 subject_country="KOR" }"#
            );
            with_tributary(false, 6, 100, None, |s| {
                assert_eq!(
                    refused(super::super::set_tribute(s, args::SetTribute { subject: CountryTag(*b"SER"), tribute_type: TributeType::Cash })),
                    (Status::Rejected, "SER cannot send tribute".into())
                );
                Ok(())
            })
            .unwrap();
            with_tributary_fixture(
                TributeFixture { can_tribute: true, owned_count: 0, current: 1, today: 100, cooldowns: &[], ui_zero_check: true, mil_amount: 1_000 },
                |s| {
                    assert_eq!(
                        refused(super::super::set_tribute(s, args::SetTribute { subject: CountryTag(*b"SER"), tribute_type: TributeType::None })),
                        (Status::Rejected, "SER cannot send tribute".into())
                    );
                    Ok(())
                },
            )
            .unwrap();
            with_tributary(true, 1, 100, None, |s| {
                assert_eq!(
                    refused(super::super::set_tribute(s, args::SetTribute { subject: CountryTag(*b"WAL"), tribute_type: TributeType::Dip })),
                    (Status::Rejected, "WAL is not a subject of the player's".into())
                );
                Ok(())
            })
            .unwrap();
            with_tributary(true, 1, 100, None, |s| {
                assert_eq!(
                    refused(super::super::set_tribute(s, args::SetTribute { subject: CountryTag(*b"SER"), tribute_type: TributeType::Cash })),
                    (Status::Rejected, "SER already pays cash tribute".into())
                );
                Ok(())
            })
            .unwrap();
            with_tributary(true, 0, 100, None, |s| {
                assert_eq!(
                    refused(super::super::set_tribute(s, args::SetTribute { subject: CountryTag(*b"SER"), tribute_type: TributeType::None })),
                    (Status::Rejected, "SER already sends no tribute".into())
                );
                Ok(())
            })
            .unwrap();
            with_tributary(true, 1, 100, None, |s| {
                let (status, msg) = refused(super::super::set_tribute(s, args::SetTribute { subject: CountryTag(*b"SER"), tribute_type: TributeType::Adm }));
                assert_eq!(status, Status::Rejected);
                assert!(msg.contains("Amount too small") && msg.contains("34 total Development"), "{msg}");
                Ok(())
            })
            .unwrap();
            with_tributary(true, 1, 100, Some(150), |s| {
                let (status, msg) = refused(super::super::set_tribute(s, args::SetTribute { subject: CountryTag(*b"SER"), tribute_type: TributeType::Dip }));
                assert_eq!(status, Status::Rejected);
                assert!(msg.contains("once every month"), "{msg}");
                Ok(())
            })
            .unwrap();
            assert!(record::posted().is_empty());

            with_tributary(true, 6, 100, None, |s| {
                super::super::set_tribute(s, args::SetTribute { subject: CountryTag(*b"SER"), tribute_type: TributeType::None })
            })
            .unwrap();
            with_tributary(true, 1, 100, None, |s| {
                super::super::set_tribute(s, args::SetTribute { subject: CountryTag(*b"SER"), tribute_type: TributeType::Dip })
            })
            .unwrap();
            assert_eq!(
                record::posted(),
                [
                    r#"set_tribute_type={ tribute_type=0 subject_country="SER" }"#,
                    r#"set_tribute_type={ tribute_type=3 subject_country="SER" }"#,
                ]
            );
        }
    }

    #[test]
    fn each_interaction_has_its_own_key_object_and_class() {
        for (n, i) in INTERACTIONS.iter().enumerate() {
            assert!(INTERACTIONS[..n].iter().all(|o| o.key != i.key && o.object != i.object && o.class != i.class), "{}", i.key);
        }
    }
}
