use super::*;
use eu4_harmony_core_native::objects::{campaign::classes, War};

struct Sides {
    attackers: Vec<Tag>,
    defenders: Vec<Tag>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shield {
    pub enemy: Tag,
    pub name: GameText,
    pub score: i32,
}

impl Sides {
    fn leaders(&self, viewer: Tag) -> Option<Leaders> {
        let (ours, theirs) = if self.attackers.contains(&viewer) {
            (&self.attackers, &self.defenders)
        } else if self.defenders.contains(&viewer) {
            (&self.defenders, &self.attackers)
        } else {
            return None;
        };
        Some(Leaders { ours: *ours.first()?, enemy: *theirs.first()? })
    }
}

struct Leaders {
    ours: Tag,
    enemy: Tag,
}

pub(super) fn shields(m: &Memory, ctx: &World) -> GResult<Snapshot> {
    let mut shields = Vec::new();
    for (war, sides) in active(m, ctx)? {
        if let Some(leaders) = sides.leaders(ctx.player.seen_as()) {
            let score = SCORE.target().call(m, [war.addr(), leaders.ours.0 as usize, leaders.enemy.0 as usize, 0, 0])? as i32;
            shields.push(Shield { enemy: leaders.enemy, name: text(war.name().read(m)?)?, score });
        }
    }
    Ok(Snapshot::Wars(shields.into_boxed_slice()))
}
fn active(m: &Memory, ctx: &World) -> GResult<Vec<(War, Sides)>> {
    let count = ctx.world.war_count(m)?;
    if !(0..=4096).contains(&count) {
        return Err("invalid active war count".to_owned().into());
    }
    let array = ctx.world.wars(m)?;
    let mut result = Vec::new();
    for i in 0..count as usize {
        let Some(w) = War::from_addr(m.ptr(array + 8 * i)?) else { continue };
        if w.vtable(m)? != m.at(classes::WAR) {
            continue;
        }
        result.push((w, Sides { attackers: w.attackers().read(m, 4096)?, defenders: w.defenders().read(m, 4096)? }));
    }
    Ok(result)
}

pub(super) fn opponents(m: &Memory, ctx: &World, target: Tag) -> GResult<Vec<(Tag, GameText)>> {
    let mut choices = Vec::new();
    for (war, sides) in active(m, ctx)? {
        if let Some(leaders) = sides.leaders(target) {
            choices.push((leaders.enemy, text(war.name().read(m)?)?));
        }
    }
    Ok(choices)
}

pub(super) struct Negotiation {
    pub opponents: Box<[Tag]>,
    pub name: GameText,
    pub score: i32,
    pub separate: bool,
}

pub(super) fn negotiation(m: &Memory, ctx: &World, actor: Tag, other: Tag) -> GResult<Negotiation> {
    for (war, sides) in active(m, ctx)? {
        let Some(leaders) = sides.leaders(actor) else { continue };
        let enemy = if sides.attackers.contains(&actor) { sides.defenders } else { sides.attackers };
        if enemy.contains(&other) {
            let score = SCORE.target().call(m, [war.addr(), actor.0 as usize, other.0 as usize, 0, 0])? as i32;
            return Ok(Negotiation {
                opponents: enemy.into_boxed_slice(),
                name: text(war.name().read(m)?)?,
                score,
                separate: leaders.ours != actor || leaders.enemy != other,
            });
        }
    }
    Err("no opposing belligerent".to_owned().into())
}

use crate::domain::CheckedCall;
use eu4_harmony_core_native::objects::Province;

const EXHAUSTION: usize = 0xd10;
const INCOME: usize = 0x7b4;
const EXPENSE: usize = 0x840;
const HISTORY: usize = 0xf0;
const RESULT_NAME: usize = 0x118;
const RESULT_PROVINCE: usize = 0x110;
const ATTACKERS_WON: usize = 0x108;
const ATTACKER_COUNTS: usize = 0x48;
const DEFENDER_COUNTS: usize = 0xc0;
static PARTICIPATION: CheckedCall<3> = CheckedCall::direct(0x148c223, "e8 88 97 90 ff", "country participation");
static ENTHUSIASM: CheckedCall<6> = CheckedCall::direct(0x148b7e7, "e8 c4 53 ee fe", "country war enthusiasm");
static SCORE: CheckedCall<5> = CheckedCall::direct(0x149050d, "e8 5e 18 90 ff", "war score for the two leaders");
static BATTLE: CheckedCall<2> = CheckedCall::direct(0x148a3a4, "e8 57 32 d5 fe", "battle score");
static START: CheckedCall<2> = CheckedCall::direct(0x1492079, "e8 62 de 8f ff", "war start date");
static GOAL: CheckedCall<1> = CheckedCall::direct(0x149221a, "e8 a1 da 8f ff", "current war goal");
static TICKING: CheckedCall<3> = CheckedCall::direct(0x1492540, "e8 1b 0f 90 ff", "ticking score for a participant");
static STRENGTH: CheckedCall<5> = CheckedCall::direct(0x1490a92, "e8 39 4c 00 00", "country strength by unit kind");
const TICK_LIMIT: usize = 0x233f150;
const HIGH_ENTHUSIASM: usize = 0x233f1a0;
const LOW_ENTHUSIASM: usize = 0x233f19c;
const GOAL_ACTIVE: usize = 0x78;
const GOAL_NAME: usize = 0x40;
pub(super) fn points() -> Vec<Point> {
    vec![
        START.point(),
        GOAL.point(),
        TICKING.point(),
        STRENGTH.point(),
        Point::keep(0x149221f, "48 8b 10 48 8b c8 ff 52 78", "war goal activity").uses(&[GOAL_ACTIVE]),
        Point::keep(0x1492245, "48 8b 08 4c 8b 41 40 48 8d 54 24 30 48 8b c8 41 ff d0", "war goal description").uses(&[GOAL_NAME]),
        Point::keep(0x149254b, "8b 0d ff cb ea 00 3b c1", "ticking score limit").uses(&[TICK_LIMIT]),
        PARTICIPATION.point(),
        ENTHUSIASM.point(),
        Point::keep(0x148bdf7, "3b 05 a3 33 eb 00 7d 12", "high war enthusiasm boundary").uses(&[HIGH_ENTHUSIASM]),
        Point::keep(0x148be11, "3b 05 85 33 eb 00 7e 12", "low war enthusiasm boundary").uses(&[LOW_ENTHUSIASM]),
        SCORE.point(),
        BATTLE.point(),
        Point::keep(0x148be9a, "8b 81 10 0d 00 00", "participant war exhaustion").uses(&[EXHAUSTION]),
        Point::keep(0x148c100, "8b 82 b4 07 00 00 03 82 b8 07 00 00 2b 82 40 08 00 00 2b 82 44 08 00 00", "participant monthly balance").uses(&[
            INCOME,
            INCOME + 4,
            EXPENSE,
            EXPENSE + 4,
        ]),
        Point::keep(0x1492338, "49 8b 85 f8 00 00 00 49 2b 85 f0 00 00 00", "war battle history").uses(&[HISTORY, HISTORY + 8]),
        Point::keep(0x1489b94, "48 81 c2 18 01 00 00", "battle name").uses(&[RESULT_NAME]),
        Point::keep(0x1489ba6, "41 0f b6 85 08 01 00 00", "attacker battle result").uses(&[ATTACKERS_WON]),
        Point::keep(0x148a4e1, "49 8b 85 10 01 00 00", "battle location").uses(&[RESULT_PROVINCE]),
        Point::keep(0x1489cbf, "41 8b 49 48 41 89 8f 84 00 00 00 41 8b 91 c0 00 00 00", "first strength values").uses(&[ATTACKER_COUNTS, DEFENDER_COUNTS]),
        Point::keep(0x1489d70, "41 8b 49 60 03 ca 41 89 8f 84 00 00 00 45 03 81 d8 00 00 00", "last strength values")
            .uses(&[ATTACKER_COUNTS + 24, DEFENDER_COUNTS + 24]),
    ]
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Participant {
    pub tag: Tag,
    pub name: GameText,
    pub leader: bool,
    pub enthusiasm: i32,
    pub rating: GameText,
    pub strength: GameText,
    pub exhaustion: i32,
    pub stability: i32,
    pub balance: i32,
    pub participation: i32,
    pub manpower: i32,
    pub forces: Forces,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Forces {
    pub infantry: i64,
    pub cavalry: i64,
    pub artillery: i64,
    pub heavy: i64,
    pub light: i64,
    pub galleys: i64,
    pub transports: i64,
}
impl Forces {
    fn read(m: &Memory, tag: Tag) -> GResult<Self> {
        let strength = |kind: usize| -> GResult<i64> {
            let mut value = 0i32;
            STRENGTH.target().call(m, [0, std::ptr::from_mut(&mut value) as usize, tag.0 as usize, kind, 0])?;
            Ok(if kind < 3 { i64::from(value) } else { i64::from(value / 1000) })
        };
        Ok(Self {
            infantry: strength(0)?,
            cavalry: strength(1)?,
            artillery: strength(2)?,
            heavy: strength(3)?,
            light: strength(4)?,
            galleys: strength(5)?,
            transports: strength(6)?,
        })
    }
    pub fn total(rows: &[Participant]) -> Self {
        let mut total = Self::default();
        for row in rows {
            let f = row.forces;
            total.infantry += f.infantry;
            total.cavalry += f.cavalry;
            total.artillery += f.artillery;
            total.heavy += f.heavy;
            total.light += f.light;
            total.galleys += f.galleys;
            total.transports += f.transports;
        }
        total
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Battle {
    pub index: usize,
    pub land: bool,
    pub name: GameText,
    pub numbers: GameText,
    pub score: i32,
    pub won: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Overview {
    pub name: GameText,
    pub start_year: i32,
    pub goal: GameText,
    pub ticking: i32,
    pub tick_frame: i32,
    pub score: i32,
    pub breakdown: GameText,
    pub us: Box<[Participant]>,
    pub them: Box<[Participant]>,
    pub battles: Box<[Battle]>,
}
impl Overview {
    pub fn variable_bytes(&self) -> usize {
        len(&self.name)
            + len(&self.goal)
            + len(&self.breakdown)
            + size_of_val(self.us.as_ref())
            + size_of_val(self.them.as_ref())
            + self.us.iter().chain(&self.them).map(|p| len(&p.name) + len(&p.rating) + len(&p.strength)).sum::<usize>()
            + size_of_val(self.battles.as_ref())
            + self.battles.iter().map(|b| len(&b.name) + len(&b.numbers)).sum::<usize>()
    }
}
fn rating(value: i32, high: i32, low: i32) -> &'static str {
    let scaled = value.wrapping_mul(1000);
    if scaled < high {
        "WAR_ENTHUSIASM_HIGH"
    } else if scaled > low {
        "WAR_ENTHUSIASM_LOW"
    } else {
        "WAR_ENTHUSIASM_MEDIUM"
    }
}

fn side(m: &Memory, ctx: &World, war: War, tags: &[Tag], enemy: Tag) -> GResult<Box<[Participant]>> {
    let high = m.i32(m.at(HIGH_ENTHUSIASM))?;
    let low = m.i32(m.at(LOW_ENTHUSIASM))?;
    let labels = [
        "LEDGER_MANPOWER",
        "LEDGER_INFANTRY",
        "LEDGER_CAVALRY",
        "LEDGER_ARTILLERY",
        "LEDGER_HEAVY_SHIP",
        "LEDGER_LIGHT_SHIP",
        "LEDGER_GALLEY",
        "LEDGER_TRANSPORT",
    ]
    .into_iter()
    .map(|key| game_string::unformatted(m, key))
    .collect::<eu4_harmony_core_base::Result<Vec<_>>>()?;
    tags.iter()
        .enumerate()
        .map(|(i, &tag)| {
            let c = crate::country(m, ctx, tag)?;
            let mut participation = 0i32;
            PARTICIPATION.target().call(m, [war.addr(), std::ptr::from_mut(&mut participation) as usize, tag.0 as usize])?;
            let enthusiasm = ENTHUSIASM.target().call(m, [c.addr(), 0, 1, enemy.0 as usize, 0x2d2d2d, 0])? as i32;
            let forces = Forces::read(m, tag)?;
            let manpower = c.manpower(m)?;
            let mut strength = Vec::new();
            for (label, value) in labels.iter().zip([
                i64::from(manpower),
                forces.infantry,
                forces.cavalry,
                forces.artillery,
                forces.heavy,
                forces.light,
                forces.galleys,
                forces.transports,
            ]) {
                if !strength.is_empty() {
                    strength.push(b'\n');
                }
                strength.extend_from_slice(label);
                strength.extend(format!(" {value}").as_bytes());
            }
            let pair = |at| -> GResult<i32> { Ok(m.i32(c.addr() + at)?.wrapping_add(m.i32(c.addr() + at + 4)?)) };
            Ok(Participant {
                tag,
                name: country_name(m, ctx, tag)?,
                leader: i == 0,
                enthusiasm,
                rating: text(game_string::unformatted(m, rating(enthusiasm, high, low))?)?,
                strength: text(strength)?,
                exhaustion: m.i32(c.addr() + EXHAUSTION)?,
                stability: c.stability(m)? / 1000,
                balance: pair(INCOME)?.wrapping_sub(pair(EXPENSE)?),
                participation,
                manpower,
                forces,
            })
        })
        .collect()
}

fn history(m: &Memory, war: War, attacking: bool) -> GResult<Box<[Battle]>> {
    let start = m.ptr(war.addr() + HISTORY)?;
    let bytes = m.ptr(war.addr() + HISTORY + 8)?.wrapping_sub(start);
    if !bytes.is_multiple_of(8) || bytes / 8 > 4096 {
        return Err("invalid battle history".to_owned().into());
    }
    let mut rows = Vec::new();
    for index in 0..bytes / 8 {
        let at = m.ptr(start + 8 * index)?;
        if at == 0 {
            continue;
        }
        let Some(p) = Province::from_addr(m.ptr(at + RESULT_PROVINCE)?) else { continue };
        let Some(g) = p.geometry(m)? else { continue };
        let won = (m.u8(at + ATTACKERS_WON)? != 0) == attacking;
        let mut score = 0i32;
        BATTLE.target().call(m, [at, std::ptr::from_mut(&mut score) as usize])?;
        let sum = |offset| -> GResult<i64> {
            let mut value = 0i64;
            for n in 0..7 {
                value += i64::from(m.i32(at + offset + n * 4)?);
            }
            Ok(value)
        };
        let a = sum(ATTACKER_COUNTS)?;
        let b = sum(DEFENDER_COUNTS)?;
        let numbers = if attacking { format!("{a} vs {b}") } else { format!("{b} vs {a}") };
        rows.push(Battle {
            index,
            land: g.terrain(m)? & 8 != 0,
            name: text(game_string::read(m, at + RESULT_NAME)?)?,
            numbers: text(numbers.into_bytes())?,
            score: if won { score } else { score.saturating_neg() },
            won,
        });
    }
    Ok(rows.into_boxed_slice())
}

pub(super) fn read(m: &Memory, ctx: &World, enemy: Tag) -> GResult<Snapshot> {
    let actor = ctx.player.seen_as();
    for (war, sides) in active(m, ctx)? {
        let attacking = sides.attackers.contains(&actor);
        let (us, them) = if attacking { (&sides.attackers, &sides.defenders) } else { (&sides.defenders, &sides.attackers) };
        if !us.contains(&actor) || !them.contains(&enemy) {
            continue;
        }
        let (score, why) = game_string::written(m, |s| SCORE.target().call(m, [war.addr(), us[0].0 as usize, them[0].0 as usize, s, 0]))?;
        let mut start = 0i32;
        START.target().call(m, [war.addr(), std::ptr::from_mut(&mut start) as usize])?;
        let goal = GOAL.target().call(m, [war.addr()])?;
        let goal = if goal != 0 && m.call(m.vslot(goal, GOAL_ACTIVE)?, &[goal])? as u8 != 0 {
            let method = m.vslot(goal, GOAL_NAME)?;
            text(game_string::written(m, |s| m.call(method, &[goal, s]))?.1)?
        } else {
            text(game_string::unformatted(m, "nowargoal")?)?
        };
        let mut ticking = 0i32;
        TICKING.target().call(m, [war.addr(), std::ptr::from_mut(&mut ticking) as usize, actor.0 as usize])?;
        let limit = m.i32(m.at(TICK_LIMIT))?;
        return Ok(Snapshot::War(Box::new(Overview {
            start_year: eu4_harmony_remote::Date(start).ymd().0,
            goal,
            ticking,
            tick_frame: if ticking >= limit {
                1
            } else if ticking > 0 {
                2
            } else if ticking == 0 {
                3
            } else if ticking > limit.saturating_neg() {
                4
            } else {
                5
            },
            name: text(war.name().read(m)?)?,
            score: score as i32,
            breakdown: text(why)?,
            us: side(m, ctx, war, us, them[0])?,
            them: side(m, ctx, war, them, us[0])?,
            battles: history(m, war, attacking)?,
        })));
    }
    Ok(Snapshot::War(Box::default()))
}
