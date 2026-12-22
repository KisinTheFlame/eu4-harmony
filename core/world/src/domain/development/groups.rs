use super::*;
use eu4_harmony_core_native::{containers, objects::IdeaGroup};
use std::collections::HashMap;

use eu4_harmony_core_native::points::GameFunction;
const TEXTURE: GameFunction<3> = GameFunction::at(0x8ef620);
const ICONS: usize = 0xe0;
const SLOTS: usize = 0x18;
const NATIONAL: usize = 0x26d0;
const PER_IDEA: usize = 0x233e18c;
const TRADITIONS: usize = 0x350;
const BONUS: usize = 0x138;
const DESCRIPTIONS: usize = 0xf8;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(TEXTURE, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "Resolve a modifier texture path"),
        Point::keep(0x8ef774usize, "4c 03 86 e0 00 00 00", "Modifier icon key vector").uses(&[ICONS]),
        Point::keep(0x32e2f7usize, "48 8b 81 40 24 00 00 3b 50 18", "Idea slots from technology").uses(&[Country::TECHNOLOGY, SLOTS]),
        Point::keep(0xfa836busize, "49 8b 95 d0 26 00 00", "Override national ideas").uses(&[NATIONAL]),
        Point::keep(0xfa6f58usize, "8b 42 08", "Number of national ideas").uses(&[Country::IDEA_GROUP_COUNT]),
        Point::keep(0xfa7e5fusize, "8b 0d 27 63 39 01", "Purchased ideas per national idea").uses(&[PER_IDEA]),
        Point::keep(0xfa70d1usize, "4d 8d b4 24 50 03 00 00", "Traditions modifier").uses(&[TRADITIONS]),
        Point::keep(0xfa7d16usize, "49 8d 8f 38 01 00 00", "Ambition modifier").uses(&[BONUS]),
        Point::keep(0xe1d460usize, "48 03 91 f8 00 00 00", "Formatted modifier descriptions").uses(&[DESCRIPTIONS]),
    ]
}
pub(super) fn index(m: &Memory, g: &ideas::Group) -> GResult<i32> {
    Ok(m.i32(g.handle.addr() + ideas::group::INDEX)?)
}

fn texture(m: &Memory, modifier: usize, index: usize) -> GResult<GameText> {
    let first = m.ptr(modifier + ICONS)?;
    if index >= containers::span(first, m.ptr(modifier + ICONS + 8)?, game_string::OBJECT, 256)? {
        return Ok(GameText::empty());
    }
    text(game_string::written(m, |out| TEXTURE.call(m, [modifier, out, index]))?.1)
}

fn description(m: &Memory, modifier: usize) -> GResult<GameText> {
    let at = modifier + DESCRIPTIONS;
    let start = m.ptr(at)?;
    let count = containers::span(start, m.ptr(at + 8)?, game_string::OBJECT, 256)?;
    let mut out = Vec::new();
    for i in 0..count {
        let line = game_string::read(m, start + i * game_string::OBJECT)?;
        if !out.is_empty() {
            out.push(b'\n')
        }
        out.extend(line);
    }
    text(out)
}

struct Capture<'a> {
    m: &'a Memory,
    actor: Tag,
    indices: HashMap<usize, u32>,
    free: bool,
}
#[derive(Clone, Copy)]
enum Mode {
    National(usize),
    Taken(usize),
    Choice,
}
impl Capture<'_> {
    fn group(&self, g: &ideas::Group, mode: Mode) -> GResult<Group> {
        let m = self.m;
        let index = index(m, g)?;
        let kind = ideas::power_of(g.category);
        let name = loc(m, &g.key)?;
        let unlocked = match mode {
            Mode::National(n) | Mode::Taken(n) => n,
            Mode::Choice => 0,
        };
        let mut cost = GameText::empty();
        let mut items = Vec::new();
        for (position, &idea) in g.ideas.iter().enumerate() {
            let key = game_string::key(m, idea + ideas::IDEA_KEY)?;
            let name = loc(m, &key)?;
            let tooltip = lines(&[&name, &loc(m, &format!("{key}_desc"))?, &description(m, idea)?])?;
            let Some(&id) = self.indices.get(&idea) else { continue };
            let buy = if matches!(mode,Mode::Taken(n) if n==position) {
                let mut spend = power::Spending::new(m, ideas::BUY_IDEA, kind, id as i32)?;
                let price = research::cost(m, &mut spend, self.actor)?;
                cost = text(price.value.to_string())?;
                Some(Offer {
                    enabled: spend.allowed(m, self.actor)?,
                    tooltip: lines(&[&tooltip, &cost, &price.description])?,
                    command: Command::Buy { index: id, kind },
                })
            } else {
                None
            };
            items.push(Idea { texture: texture(m, idea, 0)?, index: id, name, tooltip, buy });
        }
        let bonus = description(m, g.handle.addr() + BONUS)?;
        let traditions = description(m, g.handle.addr() + TRADITIONS)?;
        let action = match mode {
            Mode::National(_) => None,
            Mode::Taken(_) => Some(Offer {
                enabled: true,
                tooltip: lines(&[&loc(m, "ABANDON_IDEA_GROUP_TITLE")?, &name])?,
                command: Command::Choose { index, abandon: true },
            }),
            Mode::Choice => {
                let enabled = self.free && ideas::GROUP_ALLOWED.call(m, [g.handle.addr(), self.actor.0 as usize])? & 255 != 0;
                let trigger = if enabled {
                    GameText::empty()
                } else {
                    text(crate::conditions::Scope::new(m, self.actor, 0)?.formatted_lines(g.handle.addr() + ideas::group::TRIGGER)?)?
                };
                Some(Offer { enabled, tooltip: lines(&[&name, &trigger, &traditions, &bonus])?, command: Command::Choose { index, abandon: false } })
            }
        };
        let sprite = text(format!("GFX_idea_{}", g.key))?;
        let bonus_icon = texture(m, g.handle.addr() + BONUS, 0)?;
        let tradition_icons = if matches!(mode, Mode::National(_)) {
            [texture(m, g.handle.addr() + TRADITIONS, 0)?, texture(m, g.handle.addr() + TRADITIONS, 1)?]
        } else {
            [GameText::empty(), GameText::empty()]
        };
        let power_icon = text(match kind {
            PowerKind::Adm => "GFX_icon_powers_administrative",
            PowerKind::Dip => "GFX_icon_powers_diplomatic",
            PowerKind::Mil => "GFX_icon_powers_military",
        })?;
        let count = text(format!("{unlocked}/{}", items.len()))?;
        Ok(Group { count, power_icon, sprite, bonus_icon, tradition_icons, index, name, kind, unlocked, ideas: items, cost, bonus, traditions, action })
    }
}

fn progress(purchased: usize, per_idea: usize, count: usize) -> i32 {
    let required = per_idea.saturating_mul(count);
    if required == 0 {
        return 0;
    }
    (purchased.min(required) * 100).div_ceil(required) as i32
}

pub(super) fn capture(m: &Memory, c: Country, actor: Tag, picker: bool) -> GResult<Ideas> {
    let taken = ideas::taken(m, c)?;
    let definitions = ideas::groups(m)?;
    let indices =
        containers::pointers(m, ideas::database(m)? + ideas::IDEAS, containers::MOST)?.into_iter().enumerate().map(|(id, at)| (at, id as u32)).collect();
    let read = Capture { m, actor, indices, free: ideas::SLOT_FREE.call(m, [c.addr()])? & 255 != 0 };
    let mut national = None;
    let mut groups = Vec::new();
    let mut choices = Vec::new();
    let override_entry = m.ptr(c.addr() + NATIONAL)?;
    let mut purchased = 0;
    let lookup = |h: IdeaGroup| definitions.iter().find(|d| d.handle == h);
    if override_entry != 0 {
        if let Some(g) = IdeaGroup::from_addr(m.ptr(override_entry)?).and_then(lookup) {
            national = Some(read.group(g, Mode::National(m.i32(override_entry + Country::IDEA_GROUP_COUNT)?.max(0) as usize))?);
        }
    }
    for &(handle, n) in &taken {
        let Some(g) = handle.and_then(lookup) else { continue };
        if g.handle.free(m)? {
            if national.is_none() {
                national = Some(read.group(g, Mode::National(n as usize))?)
            }
        } else {
            purchased += n as usize;
            groups.push(read.group(g, Mode::Taken(n as usize))?);
        }
    }
    if picker {
        for g in &definitions {
            if !g.handle.free(m)? && !taken.iter().any(|(h, _)| *h == Some(g.handle)) {
                choices.push(read.group(g, Mode::Choice)?)
            }
        }
    }
    let tech = c.technology(m)?.ok_or_else(|| "missing technology".to_string())?;
    let capacity = m.i32(tech.addr() + SLOTS)?.clamp(0, 4096) as usize;
    let mut slots = Vec::new();
    for category in technology::categories(m, c)? {
        if category.kind != PowerKind::Adm {
            continue;
        }
        let levels = m.ptr(category.address + technology::CATEGORY_LEVELS)?;
        for i in 0..=category.last {
            let level = m.ptr(levels + i as usize * 8)?;
            if level == 0 {
                continue;
            }
            let added = m.i32(level + SLOTS)?.max(0) as usize;
            if added == 0 {
                continue;
            }
            if slots.len() + added > 4096 {
                return Err("too many idea group slots".to_string().into());
            }
            let name = research::name(m, level)?;
            for _ in 0..added {
                let available = slots.len() < capacity && read.free;
                let label =
                    if available { loc(m, "CV_IDEAS_GROUP_UNLOCK")? } else { format_text(m, c"CV_IDEAS_UNLOCK_ADM_LEVEL", &[(c"NAME", name.as_bytes())])? };
                let key = if available { c"CV_IDEAS_GROUP_UNLOCK_UNLOCKED" } else { c"CV_IDEAS_GROUP_UNLOCK_LOCKED" };
                let tooltip = format_text(m, key, &[(c"NAME", name.as_bytes())])?;
                slots.push(Slot { available, label, tooltip });
            }
        }
    }
    while slots.len() < capacity {
        let label = loc(m, "CV_IDEAS_GROUP_UNLOCK")?;
        slots.push(Slot { available: read.free, tooltip: label.clone(), label });
    }
    let progress = progress(purchased, m.i32(m.at(PER_IDEA))?.max(0) as usize, national.as_ref().map_or(0, |g| g.ideas.len()));
    Ok(Ideas { confirm: loc(m, "CONFIRM")?, national, groups, choices, slots, progress })
}
