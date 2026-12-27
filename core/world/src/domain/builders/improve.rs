//! Automatic improvement of relations on the diplomacy tab. Rules come
//! from the game's database. Assignments follow the country's diplomat pool.
use super::*;
use crate::{
    domain::foreign::merchants::ENVOY_ID as ENVOY,
    envoys::{self, AUTOMATION, JOB},
};
use eu4_harmony_core_native::{containers, objects::Construction, points::GameFunction};
use std::{ffi::CString, mem::offset_of};

static RULES: CheckedCall<0> = CheckedCall::direct(0x117909f, "e8 4c 8d 68 ff", "Diplomat automation rules");
static FREE: CheckedCall<1> = CheckedCall::direct(0x11777b1, "e8 2a fa ff ff", "Free diplomat without an automation rule");
static FAILURE: CheckedCall<3> = CheckedCall::direct(0x1177f58, "e8 a3 3c 34 00", "Format the unmet diplomat requirement");
const ICON_TIP: GameFunction<3> = GameFunction::at(0x1178880);
const DROP_TARGETS: GameFunction<2> = GameFunction::at(0xec60f0);
const TARGET_ARRAY: usize = 0x1d38688;
const TARGETS: usize = 0x10;
const RULE_ARRAY: usize = 0x28;
const RULE_INDEX: usize = 8;
const RULE_NAME: usize = 0x10;
const ASSIGNMENTS: usize = 0x28;
const COUNT: usize = 0x34;
const STRIDE: usize = 0x28;
const ASSIGNED_ENVOY: usize = 0x10;
const ASSIGNED_RULE: usize = 0x18;
const RECALLABLE: usize = 0x70;
const ACTION: usize = 0xa0;
const ACTION_TYPE: usize = 0xa8;
const MISSION_TYPE: usize = 0x70;
const AUTOMATE: usize = 0x363b;
const CANCEL: usize = 0x2b22;

pub(super) fn points() -> Vec<Point> {
    vec![
        RULES.point(),
        FREE.point(),
        FAILURE.point(),
        Point::keep(0x11790a7, "4c 63 60 3c 4d 85 e4 7e 41 49 8b 4f 30", "Automation rule count and entries")
            .uses(&[RULE_ARRAY + containers::ARRAY_COUNT, RULE_ARRAY + containers::ARRAY_DATA]),
        Point::keep(0x1178d3e, "8b 50 08", "Automation rule number").uses(&[RULE_INDEX]),
        Point::keep(0x11781cf, "48 83 c2 10", "Automation rule localisation key").uses(&[RULE_NAME]),
        Point::keep(0x11777c5, "48 c7 45 f0 01 00 00 00 48 8d 3d b4 0e bc 00", "One inline country per automation target list").uses(&[TARGET_ARRAY, 1]),
        Point::keep(0x117782c, "41 b9 01 00 00 00 48 8d 55 e0 ff 50 10 84 c0 75 06 83 7d d4 00", "Check the rule and its alternate targets").uses(&[TARGETS]),
        Point::method(TARGET_ARRAY, 0, DROP_TARGETS.rva(), "Release diplomat target storage"),
        Point::keep(
            DROP_TARGETS,
            "48 89 5c 24 08 57 48 83 ec 20 48 8b d9 c7 41 14 00 00 00 00 48 8d 05 7d 25 e7 00 8b fa 48 89 01 48 8b 49 08 48 8d 43 18",
            "Diplomat target list layout",
        )
        .uses(&[offset_of!(Targets, data), offset_of!(Targets, count), offset_of!(Targets, inline)]),
        Point::keep(0x11778f2, "8b 58 44", "Diplomat pool number").uses(&[ENVOY]),
        Point::keep(0x11778f5, "4c 8b 8a 98 14 00 00 45 33 d2 33 d2 33 c0 49 63 49 34", "Country automation assignments").uses(&[AUTOMATION, COUNT]),
        Point::keep(0x117790e, "4d 8b 59 28 49 8d 4b 10", "Assigned diplomat number").uses(&[ASSIGNMENTS, ASSIGNED_ENVOY]),
        Point::keep(0x117791f, "48 83 c1 28", "Automation assignment stride").uses(&[STRIDE]),
        Point::keep(0x1177939, "4d 8b 54 c3 18", "Assigned diplomat rule").uses(&[ASSIGNED_RULE]),
        Point::keep(ICON_TIP, "40 55 53 56 57 41 55 41 56 41 57 48 8d 6c 24 a0 48 81 ec 60 01 00 00", "Automated diplomat tooltip"),
        Point::keep(0x11788a7, "48 3b 51 18", "Diplomat tooltip control comparison").uses(&[offset_of!(IconTip, control)]),
        Point::keep(0x11788ff, "45 8b 47 08", "Diplomat tooltip envoy number").uses(&[offset_of!(IconTip, envoy)]),
        Point::keep(0x1178bdd, "49 8b 57 10", "Diplomat tooltip rule").uses(&[offset_of!(IconTip, rule)]),
        Point::keep(
            0x1178dd9,
            "80 79 18 02 0f 85 8f 00 00 00 48 8b 49 10 48 85 c9 0f 84 82 00 00 00 48 8b 01 ff 50 70",
            "Recall an active mission when removing a diplomat",
        )
        .uses(&[envoys::AWAY, JOB, RECALLABLE]),
        Point::keep(
            0x12bd404,
            "49 8b 8e a0 00 00 00 48 85 c9 74 08 48 8b 01 ff 50 70 eb 07 41 8b 86 a8 00 00 00",
            "Diplomat mission type in the action or assignment",
        )
        .uses(&[ACTION, MISSION_TYPE, ACTION_TYPE]),
        Point::keep(0x117840c, "c7 40 44 3b 36 00 00", "Assign a free diplomat").uses(&[AUTOMATE]),
        Point::keep(0x1177305, "c7 40 44 3b 36 00 00", "Remove an automated diplomat").uses(&[AUTOMATE]),
        Point::keep(0x1178e5a, "c7 40 44 22 2b 00 00", "Cancel the diplomat's mission").uses(&[CANCEL]),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImproveRule {
    pub index: usize,
    pub button: Choice,
    pub diplomats: Box<[AutomatedDiplomat]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutomatedDiplomat {
    pub id: i32,
    pub tooltip: GameText,
    pub delayed: GameText,
    pub orders: Box<[Command]>,
}

impl ImproveRule {
    pub(super) fn bytes(&self) -> usize {
        self.button.bytes()
            + size_of_val(&*self.diplomats)
            + self.diplomats.iter().map(|d| d.tooltip.byte_len() + d.delayed.byte_len() + size_of_val(&*d.orders)).sum::<usize>()
    }
}

#[repr(C)]
#[derive(Default)]
struct Targets {
    table: usize,
    data: usize,
    capacity: i32,
    count: i32,
    inline: u64,
}

impl Targets {
    fn prepare(&mut self, m: &Memory) -> usize {
        self.table = m.at(TARGET_ARRAY);
        self.data = &raw mut self.inline as usize;
        self.capacity = 1;
        self as *mut Self as usize
    }
}

// Row update 0x1177740 asks for at most one target in each list. A
// nonempty alternate list also enables the button when the method says no.
fn has_target(m: &Memory, actor: Tag, rule: usize) -> GResult<bool> {
    let check = m.vslot(rule, TARGETS)?;
    let mut primary = Targets::default();
    let mut alternate = Targets::default();
    let first = primary.prepare(m);
    let second = alternate.prepare(m);
    let found = m.call(check, &[rule, first, actor.0 as usize, 1, second]);
    let fallback = alternate.count != 0;
    let cleanup = DROP_TARGETS.call(m, [second, 0]);
    DROP_TARGETS.call(m, [first, 0])?;
    cleanup?;
    Ok(found? as u8 != 0 || fallback)
}

fn rules(m: &Memory) -> GResult<Vec<usize>> {
    if commands::movement::SETTING.call(m, [m.at(crate::domain::mechanics::ages::MANDATE_OF_HEAVEN)])? as u8 == 0 {
        return Ok(Vec::new());
    }
    let db = RULES.target().call(m, [])?;
    let rules = containers::array(m, db + RULE_ARRAY, 256)?;
    for (i, &rule) in rules.iter().enumerate() {
        // Command execution indexes this same array by the entry's number.
        if rule == 0 || m.i32(rule + RULE_INDEX)? != i as i32 {
            return Err("invalid diplomat rule index".to_string().into());
        }
    }
    Ok(rules)
}

pub(super) fn format_failure(m: &Memory, reason: &[u8]) -> GResult<Vec<u8>> {
    Ok(game_string::with_string(m, reason, |s| Ok(game_string::written(m, |out| FAILURE.target().call(m, [out, s, 0]))?.1))?)
}

fn button(m: &Memory, rule: usize, index: usize, actor: Tag, free: bool) -> GResult<Choice> {
    let name = game_string::read(m, rule + RULE_NAME)?;
    let key = [b"MACRO_DIPLOMACY_".as_slice(), &name.to_ascii_uppercase()].concat();
    let localized = |suffix: &[u8]| -> GResult<Vec<u8>> {
        let key = CString::new([key.as_slice(), suffix].concat()).map_err(|e| e.to_string())?;
        Ok(game_string::localized(m, key.as_ptr() as usize)?)
    };
    let label = localized(b"")?;
    let mut tip = [b"\xa7Y".as_slice(), &label, b"\xa7!"].concat();
    let enabled = free && has_target(m, actor, rule)?;
    if !enabled {
        let reason = if free { localized(b"_NO_VALID")? } else { game_string::localized(m, c"MACRO_DIPLOMACY_TARGET_NO_FREE_DIPLOMATS".as_ptr() as usize)? };
        tip.push(b'\n');
        tip.extend(format_failure(m, &reason)?);
    }
    Ok(Choice {
        label: text(label)?,
        tooltip: text(tip)?,
        delayed: text(localized(b"_DESC")?)?,
        order: enabled.then(|| Order::Assign(index).command(actor)),
        ..Choice::default()
    })
}

// The native provider compares its second argument with the stored
// control but never dereferences it. Its other inputs are the ID and rule.
#[repr(C)]
struct IconTip {
    unused: usize,
    envoy: i32,
    rule: usize,
    control: usize,
}

fn icon(m: &Memory, actor: Tag, rule: usize, assignment: Assignment) -> GResult<AutomatedDiplomat> {
    let receiver = IconTip { unused: 0, envoy: assignment.id, rule, control: 0 };
    let mut strings = [game_string::empty(), game_string::empty()];
    let main = strings.as_mut_ptr() as usize;
    let delayed = strings[1].as_ptr() as usize;
    let result = (|| {
        ICON_TIP.call(m, [&raw const receiver as usize, 0, main])?;
        Ok(AutomatedDiplomat {
            id: assignment.id,
            tooltip: text(game_string::read(m, main)?)?,
            delayed: text(game_string::read(m, delayed)?)?,
            orders: assignment.orders(actor),
        })
    })();
    let first = game_string::destroy_checked(m, main);
    game_string::destroy_checked(m, delayed)?;
    first?;
    result
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Assignment {
    index: usize,
    id: i32,
    recall: Option<Mission>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Mission {
    destination: Option<ProvinceId>,
    kind: u32,
}

impl Assignment {
    fn orders(self, actor: Tag) -> Box<[Command]> {
        let release = Order::Release(self).command(actor);
        if self.recall.is_some() {
            Box::new([release, Order::Recall(self).command(actor)])
        } else {
            Box::new([release])
        }
    }
}

fn recallable(m: &Memory, envoy: usize) -> GResult<Option<Mission>> {
    if m.u8(envoy + envoys::AWAY)? != 2 {
        return Ok(None);
    }
    let Some(job) = Construction::from_addr(m.ptr(envoy + JOB)?) else { return Ok(None) };
    if m.call(m.vslot(job.addr(), RECALLABLE)?, &[job.addr()])? as u8 != 1 {
        return Ok(None);
    }
    let destination = job.province(m)?.map(|p| p.id(m)).transpose()?.and_then(|id| ProvinceId::new(id as u32));
    let action = m.ptr(job.addr() + ACTION)?;
    let kind = if action == 0 { m.u32(job.addr() + ACTION_TYPE)? } else { m.call(m.vslot(action, MISSION_TYPE)?, &[action])? as u32 };
    Ok(Some(Mission { destination, kind }))
}

fn assignments(m: &Memory, country: Country, rules: &[usize]) -> GResult<Vec<Assignment>> {
    let automation = m.ptr(country.addr() + AUTOMATION)?;
    let data = m.ptr(automation + ASSIGNMENTS)?;
    let count = containers::bounded(m.i32(automation + COUNT)?, 1000)?;
    let mut assigned = Vec::new();
    for envoy in envoys::published_entries(m, country, envoys::Kind::Diplomat)? {
        if envoy == 0 {
            continue;
        }
        let id = m.i32(envoy + ENVOY)?;
        for n in 0..count {
            let entry = data + n * STRIDE;
            if m.i32(entry + ASSIGNED_ENVOY)? == id {
                let rule = m.ptr(entry + ASSIGNED_RULE)?;
                if let Some(index) = rules.iter().position(|&r| r == rule) {
                    assigned.push(Assignment { index, id, recall: recallable(m, envoy)? });
                }
                break;
            }
        }
    }
    Ok(assigned)
}

pub(super) fn capture(m: &Memory, country: Country, actor: Tag) -> GResult<Box<[ImproveRule]>> {
    let rules = rules(m)?;
    if rules.is_empty() {
        return Ok(Box::default());
    }
    let assigned = assignments(m, country, &rules)?;
    let free = FREE.target().call(m, [country.addr()])? as u8 != 0;
    rules
        .iter()
        .enumerate()
        .map(|(index, &rule)| {
            let button = button(m, rule, index, actor, free)?;
            let diplomats = assigned.iter().filter(|a| a.index == index).map(|&a| icon(m, actor, rule, a)).collect::<GResult<_>>()?;
            Ok(ImproveRule { index, button, diplomats })
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Order {
    Assign(usize),
    Release(Assignment),
    Recall(Assignment),
}

impl Order {
    fn command(self, actor: Tag) -> Command {
        Command { owner: actor, actor, province: None, action: Action::Automate(self) }
    }

    fn fields(self, actor: Tag) -> Block {
        let country = Block::new().tag("country", actor.letters());
        match self {
            Self::Assign(index) => country.word("rule", index).word("envoy", -1).word("value", "yes"),
            Self::Release(a) => country.word("rule", a.index).word("envoy", a.id).word("value", "no"),
            Self::Recall(a) => country.word("envoy", a.id),
        }
    }
}

pub(super) fn build<'m>(m: &'m Memory, country: Country, actor: Tag, order: Order) -> GResult<Option<NativeCommand<'m>>> {
    let rules = rules(m)?;
    let token = match order {
        Order::Assign(index) => {
            let Some(&rule) = rules.get(index) else { return Ok(None) };
            if FREE.target().call(m, [country.addr()])? as u8 == 0 || !has_target(m, actor, rule)? {
                return Ok(None);
            }
            AUTOMATE
        }
        Order::Release(a) | Order::Recall(a) => {
            if !assignments(m, country, &rules)?.contains(&a) {
                return Ok(None);
            }
            if matches!(order, Order::Recall(_)) {
                CANCEL
            } else {
                AUTOMATE
            }
        }
    };
    let Some(name) = commands::type_name(m, token as u32) else { return Ok(None) };
    Ok(NativeCommand::from_written(m, &commands::write(&name, order.fields(actor))).ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn missing_diplomats_and_missing_targets_use_distinct_localized_reasons() {
        extern "C" fn lookup(out: usize, key: *const std::ffi::c_char, _: usize, _: usize) -> usize {
            let key = unsafe { std::ffi::CStr::from_ptr(key) };
            let value: &[u8] = match key.to_bytes() {
                b"MACRO_DIPLOMACY_ALLIES_RULE" => b"1",
                b"MACRO_DIPLOMACY_ALLIES_RULE_DESC" => b"2",
                b"MACRO_DIPLOMACY_ALLIES_RULE_NO_VALID" => b"3",
                b"MACRO_DIPLOMACY_TARGET_NO_FREE_DIPLOMATS" => b"4",
                _ => b"",
            };
            unsafe { game_string::set_inline(out as *mut u8, value) };
            out
        }
        extern "C" fn reason(out: usize, key: *const u8, _: usize) -> usize {
            unsafe { game_string::set_inline(out as *mut u8, &[b'-', *key]) };
            out
        }
        extern "C" fn none(_: usize, _: usize, _: usize, _: usize, _: usize) -> usize {
            0
        }
        extern "C" fn drop_array(_: usize, _: usize) -> usize {
            0
        }
        extern "C" fn drop_text(_: usize) -> usize {
            0
        }
        let image = Image::new();
        image
            .function(game_string::LOCALIZE_AT.rva(), lookup as *const ())
            .function(game_string::DESTROY_AT.rva(), drop_text as *const ())
            .function(FAILURE.target().rva(), reason as *const ())
            .function(DROP_TARGETS.rva(), drop_array as *const ());
        let rule = Object::new(48).string(RULE_NAME, "allies_rule");
        let no_diplomats = button(image.memory(), rule.at(), 3, Tag(42), false).unwrap();
        assert_eq!(no_diplomats.label.as_bytes(), b"1");
        assert_eq!(no_diplomats.delayed.as_bytes(), b"2");
        assert_eq!(no_diplomats.tooltip.as_bytes(), b"\xa7Y1\xa7!\n-4");
        assert!(no_diplomats.order.is_none());
        let rule = rule.points_to(0, Object::new(TARGETS + 8).u64(TARGETS, none as *const () as u64));
        let no_targets = button(image.memory(), rule.at(), 3, Tag(42), true).unwrap();
        assert_eq!(no_targets.tooltip.as_bytes(), b"\xa7Y1\xa7!\n-3");
        assert!(no_targets.order.is_none());
    }

    #[test]
    fn an_alternate_target_enables_assignment_and_both_lists_are_destroyed() {
        static FREED: AtomicUsize = AtomicUsize::new(0);
        extern "C" fn check(_: usize, first: usize, actor: usize, limit: usize, second: usize) -> usize {
            // The test supplies two caller-owned arrays, as the native rule expects.
            let primary = unsafe { &*(first as *const Targets) };
            let fallback = unsafe { &mut *(second as *mut Targets) };
            if actor == 42
                && limit == 1
                && primary.capacity == 1
                && fallback.capacity == 1
                && primary.data == &raw const primary.inline as usize
                && fallback.data == &raw mut fallback.inline as usize
            {
                fallback.count = 1;
            }
            0
        }
        extern "C" fn destroy(_: usize, free_receiver: usize) -> usize {
            if free_receiver == 0 {
                FREED.fetch_add(1, Ordering::Relaxed);
            }
            0
        }
        let image = Image::new();
        image.function(DROP_TARGETS.rva(), destroy as *const ());
        let rule = Object::new(8).points_to(0, Object::new(TARGETS + 8).u64(TARGETS, check as *const () as u64));
        assert!(has_target(image.memory(), Tag(42), rule.at()).unwrap());
        assert!(!has_target(image.memory(), Tag(43), rule.at()).unwrap());
        assert_eq!(FREED.load(Ordering::Relaxed), 4);
    }

    #[test]
    fn assignments_follow_pool_order_and_reject_rebound_missions() {
        extern "C" fn recall(_: usize) -> usize {
            1
        }
        let image = Image::new();
        let m = image.memory();
        let job = Object::new(ACTION_TYPE + 8).i32(ACTION_TYPE, 7).points_to(0, Object::new(RECALLABLE + 8).u64(RECALLABLE, recall as *const () as u64));
        let away = Object::new(ENVOY + 4).i32(ENVOY, 9).u8(envoys::AWAY, 2).u64(JOB, job.at() as u64);
        let idle = Object::new(ENVOY + 4).i32(ENVOY, 3);
        let pool = Object::new(64).vector(envoys::ENVOYS, &[away.at() as u64, idle.at() as u64]);
        let entries = Object::new(2 * STRIDE).i32(ASSIGNED_ENVOY, 3).u64(ASSIGNED_RULE, 500).i32(STRIDE + ASSIGNED_ENVOY, 9).u64(STRIDE + ASSIGNED_RULE, 600);
        let holder = Object::new(AUTOMATION + 8)
            .points_to(envoys::POOLS, Object::new(32).points_to(envoys::Kind::Diplomat as usize, pool))
            .points_to(AUTOMATION, Object::new(COUNT + 4).u64(ASSIGNMENTS, entries.at() as u64).i32(COUNT, 2));
        let country = Country::from_addr(holder.at()).unwrap();
        let read = || assignments(m, country, &[500, 600]).unwrap();
        let old = read();
        assert_eq!(old[0], Assignment { index: 1, id: 9, recall: Some(Mission { destination: None, kind: 7 }) });
        assert_eq!(old[1], Assignment { index: 0, id: 3, recall: None });
        job.set(ACTION_TYPE, &8u32.to_ne_bytes());
        assert!(!read().contains(&old[0]));
        entries.set(ASSIGNED_RULE, &600u64.to_ne_bytes());
        assert!(!read().contains(&old[1]));
    }

    #[test]
    fn assigning_uses_the_free_envoy_and_removing_preserves_the_rule_and_diplomat() {
        let actor = Tag(0x415246);
        let write = |order: Order| {
            commands::write(if matches!(order, Order::Recall(_)) { "cancel_diplomat" } else { "automate_diplomat_command" }, order.fields(actor))
        };
        assert_eq!(write(Order::Assign(2)), r#"automate_diplomat_command={ country="FRA" rule=2 envoy=-1 value=yes }"#);
        let idle = Assignment { index: 2, id: 9, recall: None };
        let active = Assignment { recall: Some(Mission { destination: ProvinceId::new(183), kind: 7 }), ..idle };
        assert_eq!(idle.orders(actor).len(), 1);
        assert_eq!(&*active.orders(actor), &[Order::Release(active).command(actor), Order::Recall(active).command(actor)]);
        assert_eq!(write(Order::Release(active)), r#"automate_diplomat_command={ country="FRA" rule=2 envoy=9 value=no }"#);
        assert_eq!(write(Order::Recall(active)), r#"cancel_diplomat={ country="FRA" envoy=9 }"#);
    }
}
