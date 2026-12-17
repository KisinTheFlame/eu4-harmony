//! Leave the seven different row builders intact. Scope a filter to one
//! call, including the two province walks that revisit the same owner.
mod rows;

use super::{data, Refresh, Tag, View};
use eu4_harmony_core_base::{lang, Result};
use eu4_harmony_core_native::{
    game_string, hooked_memory,
    memory::Memory,
    objects::{
        gui::{edit_box, list_box, window},
        list, Country, World,
    },
    points::{GameFunction, Point},
};
use eu4_harmony_core_text::unicode::LedgerSearch;
use rows::{Decision, Filter, Groups, Membership, ALLIES, ENEMIES, HUMAN, RIVALS, WAR_ALLIES};
use std::{cell::Cell, collections::HashMap};

const FILTERS: usize = 0xe0;
const IDLER: usize = 0x28;
const WINDOW: usize = 0x38;
const CHECKED: usize = 0x30;
const QUERY: usize = 0x98;
const MULTIPLAYER: GameFunction<1> = GameFunction::at(0x6eaa10);
const WAR_ENEMY_LIST: usize = 0x1b88;
const WAR_ALLY_LIST: usize = 0x1bc0;
const LIMIT: usize = i16::MAX as usize + 1;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::replace_hook(0x1198a90, "48 89 6c 24 18 56 57 41 56", "ledger countries", &COUNTRIES),
        Point::replace_hook(0x119ad20, "48 89 5c 24 18 48 89 6c 24 20", "ledger scores", &SCORES),
        Point::replace_hook(0x119cbd0, "48 89 5c 24 18 55 56 41 56", "ledger technology", &TECHNOLOGY),
        Point::replace_hook(0x11956c0, "48 89 5c 24 20 55 56 57", "ledger global provinces", &PROVINCES),
        Point::replace_hook(0x119d050, "40 53 56 57 41 54 41 57", "ledger advisors", &ADVISORS),
        Point::replace_hook(0x119d7a0, "48 89 6c 24 20 57 41 56 41 57", "ledger leaders", &LEADERS),
        Point::replace_hook(0x11af130, "40 53 55 56 48 83 ec 20", "ledger centers of trade", &CENTERS),
        Point::replace_hook(0x11985a0, "48 89 5c 24 08 48 89 74 24 10", "ledger country filter", &FILTER),
        Point::keep(0x1198614, "49 8b 8d e0 00 00 00 48 8b 01 ff 50 58", "ledger filter list").uses(&[FILTERS, list_box::ENTRIES]),
        Point::keep(0x1198627, "49 8b 4d 28 e8 e0 23 55 ff", "ledger multiplayer check").uses(&[IDLER]),
        Point::keep(MULTIPLAYER, "48 89 5c 24 08 57 48 83 ec 20 48 8b 01 48 8b f9", "ledger human player filter availability"),
        Point::keep(0x1198640, "44 3b 7e 10 0f 85 42 02 00 00 40 32 ff 48 8b 06 48 8b 08 48 8b 01 ff 50 30", "ledger checkbox count and state")
            .uses(&[list::COUNT, CHECKED]),
        Point::keep(0x11986e5, "48 8b 48 10 48 8b 41 10", "next ledger filter").uses(&[list::NEXT]),
        Point::keep(0x1198701, "48 8b 83 88 1b 00 00", "ledger war enemies").uses(&[WAR_ENEMY_LIST]),
        Point::keep(0x1198755, "48 8b 83 c0 1b 00 00", "ledger war allies").uses(&[WAR_ALLY_LIST]),
        Point::keep(
            0x119888f,
            "49 8b 4d 38 48 8b 01 48 8d 15 13 c1 bc 00 ff 90 b8 00 00 00 48 8d 88 c8 00 00 00 48 8b 01 ff 90 98 00 00 00",
            "ledger edit box and query",
        )
        .uses(&[WINDOW, window::FIND_EDIT_BOX, edit_box::EDITOR, QUERY]),
    ]
}

fn checked(refresh: &Refresh, m: &Memory, ledger: usize) -> Result<u8> {
    let control = m.ptr(ledger + FILTERS)?;
    let entries = m.call(m.vslot(control, list_box::ENTRIES)?, &[control])?;
    refresh.check()?;
    let count = 6 + usize::from(MULTIPLAYER.call(m, [m.ptr(ledger + IDLER)?])? as u8 != 0);
    refresh.check()?;
    // During a rebuild the game ignores all boxes if their count differs.
    if m.i32(entries + list::COUNT)? != count as i32 {
        return Ok(0);
    }
    let mut node = m.ptr(entries)?;
    let mut mask = 0;
    for bit in 0..count {
        let item = m.ptr(node)?;
        if m.call(m.vslot(item, CHECKED)?, &[item])? as u8 != 0 {
            mask |= 1 << bit;
        }
        refresh.check()?;
        node = m.ptr(node + list::NEXT)?;
    }
    Ok(mask)
}

fn query(refresh: &Refresh, m: &Memory, ledger: usize) -> Result<Option<LedgerSearch>> {
    let window = m.ptr(ledger + WINDOW)?;
    let edit = m.call(m.vslot(window, window::FIND_EDIT_BOX)?, &[window, c"ledger_text_filter".as_ptr() as usize])?;
    refresh.check()?;
    let editor = edit + edit_box::EDITOR;
    let text = m.call(m.vslot(editor, QUERY)?, &[editor])?;
    refresh.check()?;
    Ok(LedgerSearch::new(game_string::read(m, text)?, lang::player() == lang::Language::SimpChinese))
}

fn groups(m: &Memory, world: World, viewer: Country, checked: u8) -> Result<Groups> {
    let mut groups = Groups::new(checked);
    if groups.checked & HUMAN != 0 {
        let humans = world.humans().read(m, LIMIT)?;
        if humans.is_empty() {
            return Ok(Groups::default());
        }
        groups.members = humans.into_iter().map(|value| value != 0).collect();
    }
    for (mask, head, item, next) in [
        (ALLIES, Country::ALLIES, list::ITEM, list::NEXT),
        (RIVALS, Country::RIVALS, Country::RIVAL_TAG, Country::RIVAL_NEXT),
        (ENEMIES, WAR_ENEMY_LIST, list::ITEM, list::NEXT),
        (WAR_ALLIES, WAR_ALLY_LIST, list::ITEM, list::NEXT),
    ] {
        if groups.checked & mask == 0 {
            continue;
        }
        let mut node = m.ptr(viewer.addr() + head)?;
        let mut count = 0;
        while node != 0 {
            if count >= LIMIT {
                return Err("ledger relation list bounds".into());
            }
            groups.add(Tag(m.u64(node + item)?));
            node = m.ptr(node + next)?;
            count += 1;
        }
    }
    Ok(groups)
}

struct Enumeration {
    refresh: Refresh,
    ledger: usize,
    world: World,
    viewer: Country,
    viewer_tag: Tag,
    filter: Option<Filter>,
    // Both province loops pass the manager's country pointer. Use the
    // same identity as the viewer bypass, without rereading a tag for
    // every province. These keys die on return from the native loop.
    owners: Option<HashMap<usize, bool>>,
    #[cfg(feature = "dev")]
    source: usize,
    #[cfg(feature = "dev")]
    bypassed: usize,
    #[cfg(feature = "dev")]
    audit: Option<Audit>,
}

impl Enumeration {
    fn start(refresh: Refresh, ledger: usize, by_province: bool, _source: usize) -> Result<Self> {
        let m = &hooked_memory();
        let countries = data::Countries::new(&refresh, m)?;
        let viewer = countries.get(countries.viewer()?)?;
        let viewer_tag = viewer.tag(m)?;
        let world = countries.world()?;
        Ok(Self {
            refresh,
            ledger,
            world,
            viewer,
            viewer_tag,
            filter: None,
            owners: by_province.then(HashMap::new),
            #[cfg(feature = "dev")]
            source: _source,
            #[cfg(feature = "dev")]
            bypassed: 0,
            #[cfg(feature = "dev")]
            audit: None,
        })
    }

    fn hidden(&mut self, address: usize) -> Result<bool> {
        if address == self.viewer.addr() {
            #[cfg(feature = "dev")]
            if self.filter.is_none() {
                self.bypassed += 1;
            }
            return Ok(false);
        }
        // Empty and viewer-only lists never call a control. Advisors
        // can also add the viewer's rows before this first lookup.
        let m = &hooked_memory();
        let filter = match &mut self.filter {
            Some(filter) => filter,
            None => {
                let checked = checked(&self.refresh, m, self.ledger)?;
                let groups = groups(m, self.world, self.viewer, checked)?;
                let search = query(&self.refresh, m, self.ledger)?;
                #[cfg(feature = "dev")]
                {
                    self.audit = Audit::begin(self.source, checked, search.is_some(), self.bypassed);
                }
                self.filter.insert(Filter { groups, search })
            }
        };
        if filter.unrestricted() {
            return Ok(false);
        }
        if let Some(&answer) = self.owners.as_ref().and_then(|owners| owners.get(&address)) {
            #[cfg(feature = "dev")]
            if let Some(audit) = &mut self.audit {
                audit.reused += 1;
            }
            return Ok(answer);
        }
        let country = Country::from_addr(address).ok_or("missing ledger country")?;
        let included = if filter.groups.checked == 0 {
            true
        } else {
            match filter.groups.membership(country.tag(m)?) {
                Membership::Known(value) => value,
                Membership::NeedOpinion => filter.groups.by_opinion(data::opinion(&self.refresh, m, country, self.viewer_tag)?),
            }
        };
        let answer = match filter.decision(included) {
            Decision::Hidden(value) => value,
            Decision::NeedName(search) => {
                #[cfg(feature = "dev")]
                if let Some(audit) = &mut self.audit {
                    audit.names += 1;
                }
                !search.matches(data::raw_name(&self.refresh, m, country)?)
            }
        };
        if let Some(owners) = &mut self.owners {
            if owners.len() < LIMIT {
                owners.insert(address, answer);
            }
        }
        Ok(answer)
    }
}

thread_local! {
    static CURRENT: Cell<Option<Box<Enumeration>>> = const { Cell::new(None) };
}

macro_rules! enumerate {
    ($hook:ident, $source:expr, $by_province:expr) => {
        replace_hook! {
            $hook(ctx) => {
                CURRENT.take();
                let Some(refresh) = Refresh::scheduled(View::Ledger) else { return Replace::Original };
                let enumeration = match Enumeration::start(refresh, ctx.rcx, $by_province, $source) {
                    Ok(value) => value,
                    Err(_error) => {
                        #[cfg(feature = "dev")]
                        log_once!("drawing: ledger capture failed: {}", _error);
                        return Replace::Original;
                    }
                };
                CURRENT.set(Some(Box::new(enumeration)));
                let original: unsafe extern "C" fn(usize) = unsafe { $hook.original() };
                unsafe { original(ctx.rcx) };
                let _finished = CURRENT.take();
                #[cfg(feature = "dev")]
                if let Some(audit) = _finished.and_then(|value| value.audit) {
                    audit.report(stringify!($hook));
                }
                Replace::Return
            }
        }
    };
}

enumerate!(COUNTRIES, 0, false);
enumerate!(SCORES, 1, false);
enumerate!(TECHNOLOGY, 2, false);
enumerate!(PROVINCES, 3, true);
enumerate!(ADVISORS, 4, false);
enumerate!(LEADERS, 5, false);
enumerate!(CENTERS, 6, true);

replace_hook! {
    FILTER(ctx) => {
        // Never lend a mutable filter across a call into the game.
        // A nested builder revokes our refresh even while CURRENT is empty.
        let Some(mut active) = CURRENT.take() else { return Replace::Original };
        if ctx.rcx != active.ledger || !active.refresh.valid() {
            return Replace::Original;
        }
        let hidden = match active.hidden(ctx.rdx) {
            Ok(hidden) if active.refresh.valid() => hidden,
            Ok(_) => return Replace::Original,
            Err(_error) => {
                #[cfg(feature = "dev")]
                log_once!("drawing: ledger candidate failed: {}", _error);
                return Replace::Original;
            }
        };
        #[cfg(feature = "dev")]
        if let Some(audit) = &mut active.audit {
            let original: unsafe extern "C" fn(usize, usize) -> u8 = unsafe { FILTER.original() };
            let expected = unsafe { original(ctx.rcx, ctx.rdx) };
            audit.checked += 1;
            audit.hidden += usize::from(hidden);
            if !active.refresh.valid() {
                ctx.rax = expected.into();
                return Replace::Return;
            }
            if hidden != (expected != 0) {
                log!("drawing: ledger mismatch at candidate {}", audit.checked);
                ctx.rax = expected.into();
                return Replace::Return;
            }
        }
        ctx.rax = usize::from(hidden);
        CURRENT.set(Some(active));
        Replace::Return
    }
}

#[cfg(feature = "dev")]
#[derive(Default)]
struct Audit {
    slot: usize,
    mask: u8,
    search: bool,
    bypassed: usize,
    checked: usize,
    hidden: usize,
    names: usize,
    reused: usize,
}

#[cfg(feature = "dev")]
static VERIFIED: [std::sync::atomic::AtomicBool; 7 * 128 * 2] = [const { std::sync::atomic::AtomicBool::new(false) }; 7 * 128 * 2];

#[cfg(feature = "dev")]
impl Audit {
    fn begin(source: usize, mask: u8, search: bool, bypassed: usize) -> Option<Self> {
        let slot = (source * 128 + usize::from(mask)) * 2 + usize::from(search);
        (!VERIFIED[slot].load(std::sync::atomic::Ordering::Relaxed)).then_some(Self { slot, mask, search, bypassed, ..Self::default() })
    }

    fn report(self, source: &str) {
        if self.checked > 0 {
            VERIFIED[self.slot].store(true, std::sync::atomic::Ordering::Relaxed);
            log!(
                "drawing: ledger {} mask {} search {} checked {} hidden {} names {} reused {} mismatches 0 bypassed {}",
                source,
                self.mask,
                self.search,
                self.checked,
                self.hidden,
                self.names,
                self.reused,
                self.bypassed
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_selected_lists_contribute_and_empty_player_vector_includes_everyone() {
        let m = Memory { base: 0 };
        let mut countries = vec![0usize; Country::RIVALS / 8 + 1];
        let mut world_data = vec![0usize; World::HUMANS / 8 + 3];
        let viewer = Country::from_addr(countries.as_ptr() as usize).unwrap();
        let world = World::from_addr(world_data.as_ptr() as usize).unwrap();
        let tag = |id| Tag(id << 32);
        let ally = [tag(1).0, 0, 0];
        let rival = [0, 0, tag(2).0, 0, 0, 0];
        let enemy = [tag(3).0, 0, 0];
        let war_ally = [tag(4).0, 0, 0];
        countries[Country::ALLIES / 8] = ally.as_ptr() as usize;
        countries[Country::RIVALS / 8] = rival.as_ptr() as usize;
        countries[WAR_ENEMY_LIST / 8] = enemy.as_ptr() as usize;
        countries[WAR_ALLY_LIST / 8] = war_ally.as_ptr() as usize;

        let empty = groups(&m, world, viewer, HUMAN | ALLIES).unwrap();
        assert_eq!(empty.membership(tag(3)), Membership::Known(true));
        let players = [0i32, 0, 0, 0, 0, -1];
        world_data[World::HUMANS / 8] = players.as_ptr() as usize;
        world_data[World::HUMANS / 8 + 1] = players.as_ptr_range().end as usize;
        for mask in [ALLIES, RIVALS, ENEMIES, WAR_ALLIES, HUMAN, ENEMIES | HUMAN | RIVALS] {
            let selected = groups(&m, world, viewer, mask).unwrap();
            for (index, bit) in [ALLIES, RIVALS, ENEMIES, WAR_ALLIES, HUMAN].iter().enumerate() {
                assert_eq!(selected.membership(tag(index as u64 + 1)), Membership::Known(mask & bit != 0));
            }
        }
    }
}
