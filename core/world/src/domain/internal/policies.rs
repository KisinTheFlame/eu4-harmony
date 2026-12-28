use super::{effect_lines, localized, text, trim, Choice, Ctx, Entry, GameText, Tip};
use crate::domain::internal::ChoiceExt;
use crate::{
    commands::{write, Block},
    conditions::Scope,
    domain::CheckedCall,
    economy::{ensure_paragraph_break, localized as loc, Value::Text},
    Country, GResult, Tag,
};
use eu4_harmony_core_native::{containers, game_string};
pub(super) mod totals;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::{GameFunction, Point};
/// The policies' database, made on first use by its getter: the policies at
/// `+0x10`, a `std::vector` of pointers.
pub const DATABASE: usize = 0x242bd78;
pub const POLICIES: usize = 0x10;
/// A policy: its key, its category (0 administrative, 1 diplomatic, 2
/// military), and its conditions for being offered (`potential`).
pub const KEY: usize = 0x158;
pub const CATEGORY: usize = 0x178;
pub const POTENTIAL: usize = 0x180;
/// The country's active policies: three game arrays, one for each category,
/// 0x30 bytes apart from `+0x10`, of active policies, each with its policy at
/// `+0x10`.
pub const ACTIVE: usize = 0x140;
pub const ACTIVE_LISTS: usize = 0x10;
pub const ACTIVE_STRIDE: usize = 0x30;
pub const ACTIVE_POLICY: usize = 0x10;
/// `(country + ACTIVE, policy, reasons) -> bool`: whether the country may
/// enable the policy, writing why not into the `std::string` reasons.
pub const CHECK: GameFunction<3> = GameFunction::at(0x958e10);
pub(in crate::domain) const MODIFIER_LINES: GameFunction<4> = GameFunction::at(0x8ebc60);
const CAN_REPEAL: GameFunction<3> = GameFunction::at(0x9594d0);
static FREE_LINE: CheckedCall<3> = CheckedCall::direct(0xfc8a36, "e8 c5 31 4f 00", "Format a free policy slot");
const ACTIVE_COUNT_IN_CATEGORY: usize = 0x1c;
const POLICY_POWER_COST: usize = 0x233da9c;
const POLICY_MIN_YEARS: usize = 0x233f6b4;
const DISPLAY_NAME: usize = 0x18;
const IDEAS: usize = 0x320;
const IDEA_KEY: usize = 0x10;
const IDEA_NAME: usize = 8;
const EFFECT_LABEL: usize = 0x58;
const ENACT: usize = 0x270;
const REPEAL: usize = 0x2a8;
const EFFECT_VECTOR: usize = 0x10;

pub fn points() -> Vec<Point> {
    let mut points = vec![
        Point::keep(MODIFIER_LINES, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 55", "Policy modifier lines for a country"),
        Point::keep(CAN_REPEAL, "48 89 5c 24 18 55 56 57 41 54 41 55 41 56", "Check the date a policy can be repealed"),
        Point::keep(0xfc9172, "42 8b 5c c1 1c", "Active policies in category count").uses(&[ACTIVE_COUNT_IN_CATEGORY]),
        Point::keep(0xfc918b, "0f af 05 0a 49 37 01", "Policy monthly monarch power cost").uses(&[POLICY_POWER_COST]),
        Point::keep(0xfc91f5, "8b 0d b9 64 37 01", "Policy minimum active years").uses(&[POLICY_MIN_YEARS]),
        FREE_LINE.point(),
        Point::keep(0xfc9b8d, "49 8d 54 24 18", "Localized policy name").uses(&[DISPLAY_NAME]),
        Point::keep(0xfc776b, "48 8b 87 20 03 00 00 48 8b 10 48 83 c2 10", "Policy idea group sprites").uses(&[IDEAS, IDEA_KEY]),
        Point::keep(0xfc7e2e, "48 8b 88 20 03 00 00 48 8b 49 08 48 8b 01 48 8d 55 60 ff 50 08", "Policy idea group name").uses(&[IDEAS, IDEA_NAME]),
        Point::keep(0xfc9bce, "4c 8b 51 58", "Policy effect label").uses(&[EFFECT_LABEL]),
        Point::keep(0xfca2bc, "48 81 c1 70 02 00 00", "Effects of enacting a policy").uses(&[ENACT]),
        Point::keep(0xfca577, "48 8d 8f a8 02 00 00", "Effects of repealing a policy").uses(&[REPEAL]),
        Point::keep(0xfca0bb, "48 8b 81 88 02 00 00 48 2b 81 80 02 00 00", "Policy enact effect vector")
            .uses(&[ENACT + EFFECT_VECTOR, ENACT + EFFECT_VECTOR + 8]),
        Point::keep(0xfca338, "48 8b 81 c0 02 00 00 48 2b 81 b8 02 00 00", "Policy repeal effect vector")
            .uses(&[REPEAL + EFFECT_VECTOR, REPEAL + EFFECT_VECTOR + 8]),
        Point::keep(0x95770ausize, "48 8b 05 67 46 ad 01 48 85 c0", "policies database").uses(&[DATABASE]),
        Point::keep(0x959867usize, "48 8b 70 10", "policies database's walk").uses(&[POLICIES]),
        Point::keep(0x959882usize, "45 3b b0 78 01 00 00", "policy category").uses(&[CATEGORY]),
        Point::keep(CHECK, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55 41 54", "policy check"),
        // The enable command's check: the active policies of the country
        // named, the policy found by its key.
        Point::keep(0x48b340usize, "48 81 c1 40 01 00 00 48 8b d0 e8", "policy command check").uses(&[ACTIVE]),
        // The active policies' writer: three arrays from `+0x10`, and each
        // active policy's policy and key.
        Point::keep(0x4209fbusize, "4c 8d 71 10 41 bf 03 00 00 00 49 63 6e 0c", "active policies").uses(&[ACTIVE_LISTS]),
        Point::keep(0x95870fusize, "48 8b 59 10", "active policy").uses(&[ACTIVE_POLICY]),
        Point::keep(0x958721usize, "48 81 c3 58 01 00 00", "policy key").uses(&[KEY]),
    ];
    points.extend(totals::points());
    points
}

pub fn database(m: &Memory) -> GResult<usize> {
    match m.ptr(m.at(DATABASE))? {
        0 => Err("the policies are not read yet".to_string().into()),
        database => Ok(database),
    }
}

/// The policies the player has enabled.
pub fn active(m: &Memory, country: Country) -> GResult<Vec<usize>> {
    let mut active = Vec::new();
    for list in 0..3 {
        for item in containers::array(m, country.addr() + ACTIVE + ACTIVE_LISTS + list * ACTIVE_STRIDE - containers::ARRAY_DATA, containers::MOST)? {
            active.push(m.ptr(item + ACTIVE_POLICY)?);
        }
    }
    Ok(active)
}

/// The enable and disable commands: the policy by its key and the country.
pub fn written(command: &str, country: Tag, policy: &str) -> String {
    write(command, Block::new().quoted("policy", policy).tag("country", country.letters()))
}

fn finish_line(bytes: &mut Vec<u8>) {
    if !bytes.is_empty() && !bytes.ends_with(b"\n") {
        bytes.push(b'\n');
    }
}

// The two slot templates dispatch through different methods at +0x68.
// The separate modifier list has its own hover, outside the slot boxes.
pub(super) fn vacant(m: &Memory, free: bool) -> GResult<Tip> {
    let mut delayed = localized(m, "POLICY_EXPLANATION")?.into_bytes();
    if free {
        finish_line(&mut delayed);
        let value = localized(m, "FREE_POLICY_EXPLANATION")?;
        let (_, line) = game_string::with_string(m, value.as_bytes(), |input| game_string::written(m, |out| FREE_LINE.target().call(m, [out, input, 1])))?;
        delayed.extend(line);
    }
    Ok(Tip::new(localized(m, "ADD_POLICY")?, trim(m, &delayed)?))
}

fn effect_caption(m: &Memory, policy: usize, tag: Tag) -> GResult<GameText> {
    let scale = 1000i32;
    let method = m.vslot(policy, EFFECT_LABEL)?;
    text(game_string::written(m, |out| m.call(method, &[policy, out, 0, 0, 0, tag.0 as usize, 0, (&raw const scale) as usize]))?.1)
}

fn append_effects(m: &Memory, policy: usize, scope: &mut Scope, bytes: &mut Vec<u8>, effect: usize) -> GResult<()> {
    let block = policy + effect;
    let first = m.ptr(block + EFFECT_VECTOR)?;
    let end = m.ptr(block + EFFECT_VECTOR + 8)?;
    if containers::span(first, end, size_of::<usize>(), containers::MOST)? != 0 {
        ensure_paragraph_break(bytes);
        bytes.extend(localized(m, if effect == ENACT { "POLICY_ENACT_EFFECT" } else { "POLICY_REPEAL_EFFECT" })?.into_bytes());
        finish_line(bytes);
        bytes.extend(effect_lines(m, block, scope.address())?.into_bytes());
    }
    Ok(())
}

fn modifiers(m: &Memory, ctx: &Ctx, policy: usize) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| MODIFIER_LINES.call(m, [policy, out, ctx.player.0 as usize, 0]))?.1)
}

pub(super) fn candidate(m: &Memory, ctx: &Ctx, policy: usize, id: u64) -> GResult<Entry> {
    let key = game_string::key(m, policy + KEY)?;
    let (allowed, why) = game_string::written(m, |out| CHECK.call(m, [ctx.country.addr() + ACTIVE, policy, out]))?;
    let mut delayed = modifiers(m, ctx, policy)?;
    let mut scope = Scope::new(m, ctx.player, 0)?;
    append_effects(m, policy, &mut scope, &mut delayed, ENACT)?;
    append_effects(m, policy, &mut scope, &mut delayed, REPEAL)?;
    let title = text(game_string::read(m, policy + DISPLAY_NAME)?)?;
    let caption = effect_caption(m, policy, ctx.player)?;
    let enabled = allowed as u8 != 0;
    let mut choice = Choice::new(text(why)?, text(delayed)?, enabled.then(|| written("enable_unlockable", ctx.player, &key)))?;
    if enabled {
        let category = m.i32(policy + CATEGORY)?.clamp(0, 2) as usize;
        let active_in_cat = m.i32(ctx.country.addr() + ACTIVE + category * ACTIVE_STRIDE + ACTIVE_COUNT_IN_CATEGORY)?;
        let free_slots = super::council::FREE.call(m, [ctx.country.addr() + ACTIVE, category, 0])? as i32;
        let cost = (active_in_cat + 1 - free_slots).max(0).wrapping_mul(m.i32(m.at(POLICY_POWER_COST))?);
        let power_type = localized(m, ["MON_ADM_LONG", "MON_DIP_LONG", "MON_MIL_LONG"][category])?;
        let years = m.i32(m.at(POLICY_MIN_YEARS))?.to_string();
        let mut body = loc(
            m,
            c"CONFIRMADDPOLICY_TEXT",
            [
                (c"NAME", Text(title.as_bytes())),
                (c"COST", crate::economy::Value::Integer(cost)),
                (c"TYPE", Text(power_type.as_bytes())),
                (c"YEARS", Text(years.as_bytes())),
                (c"EFFECTS", Text(caption.as_bytes())),
            ],
        )?
        .into_bytes();
        append_effects(m, policy, &mut scope, &mut body, ENACT)?;
        choice = choice.confirmed(localized(m, "CONFIRMADDPOLICY")?, text(body)?);
    }
    let icon = crate::domain::development::texture(m, policy, 0)?;
    Ok(Entry { id, choice, frame: 1, values: Box::new([title, caption, icon]) })
}

pub(super) fn slot(m: &Memory, ctx: &Ctx, policy: usize, id: u64, order: usize) -> GResult<Entry> {
    let key = game_string::key(m, policy + KEY)?;
    let raw_name = game_string::read(m, policy + DISPLAY_NAME)?;
    let mut main = b"\xa7Y".to_vec();
    main.extend(&raw_name);
    main.extend_from_slice(b"\xa7!\n");
    main.extend(effect_caption(m, policy, ctx.player)?.into_bytes());
    ensure_paragraph_break(&mut main);
    main.extend(modifiers(m, ctx, policy)?);
    let ideas = m.ptr(policy + IDEAS)?;
    let group = |i: usize| -> GResult<usize> {
        if ideas == 0 {
            return Err("missing active policy idea groups".to_string().into());
        }
        Ok(m.ptr(ideas + i * size_of::<usize>())?)
    };
    let name = |at| game_string::written(m, |out| m.call(m.vslot(at, IDEA_NAME)?, &[at, out])).map(|(_, name)| name);
    let sprite = |at| {
        let mut bytes = b"GFX_idea_".to_vec();
        bytes.extend(game_string::read(m, at + IDEA_KEY)?);
        text(bytes)
    };
    let first = group(0)?;
    let second = group(1)?;
    let mut delayed = loc(m, c"ACTIVE_POLICY_INTERACTION_TOOLTIP_DESC", [(c"IDEA1", Text(&name(first)?)), (c"IDEA2", Text(&name(second)?))])?.into_bytes();
    ensure_paragraph_break(&mut delayed);
    let (allowed, why) = game_string::written(m, |out| CAN_REPEAL.call(m, [ctx.country.addr() + ACTIVE, policy, out]))?;
    delayed.extend(why);
    let mut scope = Scope::new(m, ctx.player, 0)?;
    append_effects(m, policy, &mut scope, &mut delayed, REPEAL)?;
    delayed.extend(localized(m, "ACTIVE_POLICY_INTERACTION_TOOLTIP_SHOW")?.into_bytes());
    let may_remove = allowed as u8 != 0;
    if may_remove {
        delayed.extend(localized(m, "ACTIVE_POLICY_INTERACTION_TOOLTIP_REMOVE")?.into_bytes());
    }
    let mut choice = Choice::new(text(main)?, text(delayed)?, may_remove.then(|| written("disable_unlockable", ctx.player, &key)))?;
    if may_remove {
        let mut body = loc(m, c"CONFIRMCANCELPOLICY_TEXT", [(c"NAME", Text(&raw_name))])?.into_bytes();
        append_effects(m, policy, &mut scope, &mut body, REPEAL)?;
        choice = choice.confirmed(localized(m, "CONFIRMCANCELPOLICY")?, text(body)?);
    }
    Ok(Entry { id, choice, frame: order as i32, values: Box::new([sprite(first)?, sprite(second)?]) })
}
