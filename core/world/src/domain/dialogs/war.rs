use super::*;
use eu4_harmony_core_native::objects::{campaign::classes, ValList, War};

use super::formatting::{native, signed, tip_bytes, yellow, Tip, Values};
use crate::commands::movement::SETTING;
use eu4_harmony_core_native::{objects::war_peace as layout, points::GameFunction};
use std::ffi::CStr;
static NAMES: CheckedCall<3> = CheckedCall::direct(0xb7ebf3, "e8 08 4f 8a ff", "list opposing countries");
static NUMBER: CheckedCall<2> = CheckedCall::direct(0xb7eaa8, "e8 f3 4e b8 00", "integer score text");
static APPEND: CheckedCall<2> = CheckedCall::direct(0xb7ebb8, "e8 b3 53 b8 00", "append strip separator");
static INT: CheckedCall<2> = CheckedCall::direct(0x148ba89, "e8 e2 a7 27 00", "factor digits");
const PERCENTAGE: usize = 0xb7ea8f;
const GAIN: usize = 0xb7eab4;
const LOSS: usize = 0xb7ead1;
const DASH: usize = 0xb7eaef;
const NEW_LINE: usize = 0xb7ebad;
const FAVORABLE: usize = 0x148baf2;
const FACTOR_END: usize = 0x148bb71;
pub(in crate::domain) fn append_literal(m: &Memory, target: usize, site: usize) -> Result<(), String> {
    let instruction = m.at(site);
    let literal = (instruction + 7).wrapping_add_signed(m.i32(instruction + 3)? as isize);
    APPEND.target().call(m, [target, literal])?;
    Ok(())
}

fn strip_tip(m: &Memory, war: War, viewer: Tag, enemy: Tag, opponents: &[Tag]) -> GResult<Tip> {
    let score = SCORE.target().call(m, [war.addr(), viewer.0 as usize, enemy.0 as usize, 0, 0])? as i32;
    let number = game_string::written(m, |s| NUMBER.target().call(m, [s, score as usize]))?.1;
    let start = opponents.as_ptr() as usize;
    let end = start + size_of_val(opponents);
    let tags = [start, end, end];
    let empty = [0usize; 3];
    let countries = game_string::written(m, |s| NAMES.target().call(m, [s, tags.as_ptr() as usize, empty.as_ptr() as usize]))?.1;
    let name = war.name().read(m)?;
    let main = game_string::written(m, |s| {
        game_string::append_checked(m, s, &name)?;
        append_literal(m, s, DASH)?;
        append_literal(m, s, if score < 0 { LOSS } else { GAIN })?;
        game_string::append_checked(m, s, &number)?;
        append_literal(m, s, PERCENTAGE)?;
        append_literal(m, s, NEW_LINE)?;
        game_string::append_checked(m, s, &countries)?;
        Ok::<_, String>(())
    })?
    .1;
    Ok(Tip { main: text(main)?, delayed: text(game_string::unformatted(m, "WAR_PROGRESS_ICON_D")?)? })
}
const RELATION_WAR: GameFunction<1> = GameFunction::at(0xa68a40);
static PROGRESS: CheckedCall<3> = CheckedCall::direct(0x8162af, "e8 1c 83 ca 00", "war strip score");
static WAR_MOOD: CheckedCall<4> = CheckedCall::direct(0x816329, "e8 f2 f7 57 00", "opposing war enthusiasm");
static OPPOSITE: CheckedCall<3> = CheckedCall::direct(0x149002f, "e8 4c 44 90 ff", "opposing war leader");
static CONDOTTIERI: CheckedCall<4> = CheckedCall::direct(0x1490b6d, "e8 de 42 5d ff", "rented troops");
static SHIPS: CheckedCall<4> = CheckedCall::direct(0x1490c69, "e8 b2 1c 8e ff", "ship count by type");
static RECORD: CheckedCall<2> = CheckedCall::direct(0x1490df6, "e8 55 4b 90 ff", "war participant record");
static HIDDEN: CheckedCall<0> = CheckedCall::direct(0x1491912, "e8 89 53 00 00", "hide enemy ledger");
static LAND_COUNT: CheckedCall<3> = CheckedCall::direct(0x1491660, "e8 bb db 02 00", "large land force");
static LOSS_COUNT: CheckedCall<3> = CheckedCall::direct(0x14914e2, "e8 79 dc 02 00", "large losses");
static FULL_ALLY: CheckedCall<3> = CheckedCall::direct(0x148c7a3, "e8 48 cd 8f ff", "full ally");
static CAN_LEAD: CheckedCall<3> = CheckedCall::direct(0x1493ab7, "e8 64 6c f6 fe", "leadership conditions");
static CAN_OFFER: CheckedCall<3> = CheckedCall::direct(0x148fef1, "e8 3a b7 10 ff", "open peace negotiation");
static CAN_SURRENDER: CheckedCall<3> = CheckedCall::direct(0x148ffbb, "e8 40 9d 05 ff", "surrender conditions");
static SURRENDER_TIP: CheckedCall<3> = CheckedCall::direct(0x1493b60, "e8 8b ef 10 ff", "surrender explanation");
static DESCRIPTION: CheckedCall<2> = CheckedCall::direct(0x1493b75, "e8 d6 b7 05 ff", "diplomatic offer text");
static LEADER_RULE: CheckedCall<0> = CheckedCall::direct(0x149019c, "e8 3f 94 c9 fe", "leadership rule");
static ELIGIBLE: CheckedCall<1> = CheckedCall::direct(0x14901ad, "e8 9e ee 33 ff", "leadership eligibility");
static INDIVIDUAL: CheckedCall<2> = CheckedCall::direct(0x148cdde, "e8 5d 10 00 00", "separate score tooltip");
static DECIMAL: CheckedCall<4> = CheckedCall::direct(0x148bef1, "e8 5a 79 27 00", "war exhaustion decimal buffer");
static GROUPED: CheckedCall<3> = CheckedCall::direct(0x1489daa, "e8 61 ee 65 ff", "battle numbers");
static EXHAUSTION: CheckedCall<5> = CheckedCall::direct(0x148bf44, "e8 17 d7 ff ff", "color war exhaustion");
static STABILITY: CheckedCall<5> = CheckedCall::direct(0x148c09e, "e8 cd d1 ff ff", "color stability");

const PARTICIPANT_TIP: GameFunction<3> = GameFunction::at(0x148cce0);
const BATTLE_TIP: GameFunction<3> = GameFunction::at(0x148a6d0);
const NO_CB: usize = 0x233d8b8;
const GLOW_RULE: usize = crate::Country::SHIELD_GLOW;
struct Sides {
    attackers: Vec<Tag>,
    defenders: Vec<Tag>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shield {
    pub enemy: Tag,
    pub progress: GameText,
    pub sprite: &'static [u8],
    pub tip: Tip,
    pub enthusiasm: Tip,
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

struct StripWar {
    war: War,
    leaders: Leaders,
    opponents: Vec<Tag>,
}

// The menubar walks the viewer's enemy list, which can interleave
// participants in different wars. Only a leader's node creates a row.
fn strip_wars(m: &Memory, country: Country) -> GResult<Vec<StripWar>> {
    let enemies = ValList::<Tag>::from_addr(country.addr() + 0x1b88).ok_or_else(|| "missing war enemies".to_owned())?;
    let mut rows = Vec::new();
    for enemy in enemies.read(m, 32768)? {
        let Some(relation) = country.relations().get(m, enemy.index() as usize, 32768)? else { continue };
        let Some(war) = War::from_addr(RELATION_WAR.call(m, [relation.addr()])?) else { continue };
        if war.vtable(m)? != m.at(classes::WAR) {
            continue;
        }
        let (Some(attacker), Some(defender)) = (war.attackers().get(m, 0, 4096)?, war.defenders().get(m, 0, 4096)?) else { continue };
        let (ours, opponents) = if attacker == enemy {
            (defender, war.attackers())
        } else if defender == enemy {
            (attacker, war.defenders())
        } else {
            continue;
        };
        rows.push(StripWar { war, leaders: Leaders { ours, enemy }, opponents: opponents.read(m, 4096)? });
    }
    Ok(rows)
}

pub(super) fn shields(m: &Memory, ctx: &World) -> GResult<Snapshot> {
    let mut shields = Vec::new();
    let viewer = ctx.player.seen_as();
    for StripWar { war, leaders, opponents } in strip_wars(m, crate::country(m, ctx, viewer)?)? {
        let score = SCORE.target().call(m, [war.addr(), leaders.ours.0 as usize, leaders.enemy.0 as usize, 0, 0])? as i32;
        let mut mood = 0i32;
        let mut enthusiasm = game_string::unformatted(m, "WAR_ENTHUSIASM")?;
        enthusiasm.extend(
            game_string::written(m, |s| WAR_MOOD.target().call(m, [war.addr(), std::ptr::from_mut(&mut mood) as usize, leaders.enemy.0 as usize, s]))?.1,
        );
        let sprite: &[u8] = if mood < m.i32(m.at(HIGH_ENTHUSIASM))? {
            b"GFX_war_enthusiasm_high"
        } else if mood > m.i32(m.at(LOW_ENTHUSIASM))? {
            b"GFX_war_enthusiasm_low"
        } else {
            b"GFX_war_enthusiasm_medium"
        };
        // The native percentage writer owns the sign color, including neutral yellow.
        let progress = text(game_string::written(m, |s| PROGRESS.target().call(m, [s, score as usize, 1]))?.1)?;
        shields.push(Shield {
            enemy: leaders.enemy,
            progress,
            sprite,
            tip: strip_tip(m, war, viewer, leaders.enemy, &opponents)?,
            enthusiasm: Tip::from(text(enthusiasm)?),
        });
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
    pub allies: Box<[Tag]>,
    pub war: War,
    pub name: GameText,
    pub score: i32,
    pub separate: bool,
}

pub(super) fn negotiation(m: &Memory, ctx: &World, actor: Tag, other: Tag) -> GResult<Negotiation> {
    for (war, sides) in active(m, ctx)? {
        let Some(leaders) = sides.leaders(actor) else { continue };
        let (allies, enemy) = if sides.attackers.contains(&actor) { (sides.attackers, sides.defenders) } else { (sides.defenders, sides.attackers) };
        if enemy.contains(&other) {
            let score = SCORE.target().call(m, [war.addr(), actor.0 as usize, other.0 as usize, 0, 0])? as i32;
            return Ok(Negotiation {
                opponents: enemy.into_boxed_slice(),
                allies: allies.into_boxed_slice(),
                war,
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
pub(super) static SCORE: CheckedCall<5> = CheckedCall::direct(0x149050d, "e8 5e 18 90 ff", "war score for the two leaders");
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
        NAMES.point(),
        NUMBER.point(),
        APPEND.point(),
        INT.point(),
        Point::keep(PERCENTAGE, "48 8d 15 f2 d4 0c 01", "war text percentage"),
        Point::keep(GAIN, "48 8d 15 1d 36 0c 01", "war text gain"),
        Point::keep(LOSS, "48 8d 15 04 36 0c 01", "war text loss"),
        Point::keep(DASH, "48 8d 15 7e 3f 0b 01", "war text dash"),
        Point::keep(NEW_LINE, "48 8d 15 ac 7d 15 01", "war text new line"),
        Point::keep(FAVORABLE, "48 8d 15 cf 92 7b 00", "war text favorable"),
        Point::keep(FACTOR_END, "48 8d 15 94 6e 7a 00", "war text factor end"),
        Point::keep(0x815e35, "48 8b bf 88 1b 00 00", "Menubar enemy list").uses(&[0x1b88]),
        Point::keep(0x815e7f, "48 81 c1 10 15 00 00", "Menubar enemy relations").uses(&[Country::RELATIONS]),
        Point::keep(RELATION_WAR, "48 8b 11 48 8b 41 10 48 c1 e8 20 98 48 8b 4a 50 4c 63 42 5c", "War with a diplomatic counterpart"),
        PROGRESS.point(),
        WAR_MOOD.point(),
        OPPOSITE.point(),
        CONDOTTIERI.point(),
        SHIPS.point(),
        RECORD.point(),
        HIDDEN.point(),
        LAND_COUNT.point(),
        LOSS_COUNT.point(),
        FULL_ALLY.point(),
        CAN_LEAD.point(),
        CAN_OFFER.point(),
        CAN_SURRENDER.point(),
        SURRENDER_TIP.point(),
        DESCRIPTION.point(),
        LEADER_RULE.point(),
        ELIGIBLE.point(),
        INDIVIDUAL.point(),
        DECIMAL.point(),
        Point::keep(0x148b8b3, "0f b6 43 28", "enthusiasm factor sign").uses(&[0x28]),
        GROUPED.point(),
        EXHAUSTION.point(),
        STABILITY.point(),
        Point::keep(PARTICIPANT_TIP, "48 89 5c 24 08 48 89 54 24 10 55 56 57", "war participant tooltip"),
        Point::keep(BATTLE_TIP, "48 89 5c 24 08 48 89 54 24 10 55 56 57", "battle tooltip"),
        Point::keep(0x14921c2, "48 3b 05 ef b6 ea 00", "missing casus belli").uses(&[NO_CB]),
        Point::keep(0x149228a, "4c 8b 91 a0 00 00 00", "war goal progress").uses(&[0xa0]),
        Point::keep(0x14901ba, "80 be 8f 28 00 00 00", "war leadership rank").uses(&[GLOW_RULE]),
        Point::keep(0x1490c54, "48 81 c1 18 0d 00 00", "ship list").uses(&[Country::UNITS]),
        Point::keep(0x148c760, "41 8b 44 cb 18", "raw participation").uses(&[0x18]),
        Point::keep(
            0x1490dfb,
            "4c 8b d8 48 85 c0 0f 84 81 00 00 00 8b 50 40 03 50 3c 03 50 38 8b 48 4c 03 48 48 03 48 44 03 d1 8b 40 58 41 03 43 54",
            "participant losses",
        )
        .uses(&[0x38, 0x3c, 0x40, 0x44, 0x48, 0x4c, 0x54, 0x58]),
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
        Point::keep(0x148be9a, "8b 81 10 0d 00 00", "participant war exhaustion").uses(&[crate::Country::WAR_EXHAUSTION]),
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
    pub exhaustion_text: GameText,
    pub stability_text: GameText,
    pub balance_text: GameText,
    pub participation_text: GameText,
    pub tips: Vec<(&'static CStr, Tip)>,
    pub no_peace: bool,
    pub no_full_ally: bool,
    pub exhaustion: i32,
    pub stability: i32,
    pub balance: i32,
    pub participation: i32,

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
    losses: [i32; 3],
}
impl Forces {
    fn read(m: &Memory, war: War, c: Country, tag: Tag) -> GResult<Self> {
        let rented = SETTING.call(m, [m.at(crate::domain::development::DLC_CONDOTTIERI)])? as u8 != 0;
        let strength = |kind: usize| -> GResult<i64> {
            let mut value = 0i32;
            let out = std::ptr::from_mut(&mut value) as usize;
            if kind >= 3 {
                SHIPS.target().call(m, [c.addr() + Country::UNITS, out, kind, 0x2d2d2d])?;
                return Ok(i64::from(value / 1000));
            }
            STRENGTH.target().call(m, [0, out, tag.0 as usize, kind, 0])?;
            let base = i64::from(value);
            if !rented {
                return Ok(base);
            }
            CONDOTTIERI.target().call(m, [out, tag.0 as usize, kind, 0])?;
            Ok(base + i64::from(value))
        };
        let mut losses = [0; 3];
        let record = RECORD.target().call(m, [war.addr(), tag.0 as usize])?;
        if record != 0 {
            for i in 0..21 {
                let value = m.i32(record + 0x38 + i * 4)?;
                if i < 9 {
                    losses[0] += value;
                    if i % 3 == 1 {
                        losses[1] += value;
                    }
                } else {
                    losses[2] += value;
                }
            }
        }
        Ok(Self {
            losses,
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
            for (sum, n) in total.losses.iter_mut().zip(f.losses) {
                *sum += n;
            }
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
    pub outcome: GameText,
    pub tips: Vec<(&'static CStr, Tip)>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Overview {
    pub name: GameText,
    pub started: GameText,
    pub date: i32,
    pub max_score: i32,
    pub cb: GameText,
    pub progress: Option<i32>,
    pub can_offer: bool,
    pub surrender: bool,
    pub leadership: bool,
    pub losses: bool,
    pub counts: Vec<(&'static CStr, GameText, Tip)>,
    pub tips: Vec<(&'static CStr, Tip)>,
    pub goal: GameText,

    pub tick_frame: i32,
    pub score: i32,

    pub us: Box<[Participant]>,
    pub them: Box<[Participant]>,
    pub battles: Box<[Battle]>,
}
impl Overview {
    pub fn variable_bytes(&self) -> usize {
        len(&self.name)
            + len(&self.goal)
            + len(&self.started)
            + len(&self.cb)
            + tip_bytes(&self.tips)
            + size_of_val(self.counts.as_slice())
            + self.counts.iter().map(|(_, v, t)| len(v) + t.bytes()).sum::<usize>()
            + size_of_val(self.us.as_ref())
            + size_of_val(self.them.as_ref())
            + self
                .us
                .iter()
                .chain(&self.them)
                .map(|p| {
                    len(&p.name)
                        + len(&p.rating)
                        + len(&p.exhaustion_text)
                        + len(&p.stability_text)
                        + len(&p.balance_text)
                        + len(&p.participation_text)
                        + tip_bytes(&p.tips)
                })
                .sum::<usize>()
            + size_of_val(self.battles.as_ref())
            + self.battles.iter().map(|b| len(&b.name) + len(&b.numbers) + len(&b.outcome) + tip_bytes(&b.tips)).sum::<usize>()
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

fn percentage(value: i32) -> GResult<GameText> {
    yellow(format!("{}%", value / 10))
}

// These two string constructors receive the color boundaries in XMM2/XMM3.
fn colored(m: &Memory, method: &CheckedCall<5>, value: f32, number: &[u8], red: f32, green: f32) -> GResult<GameText> {
    type Write = unsafe extern "system" fn(usize, usize, f32, f32, f32) -> usize;
    let write: Write = unsafe { std::mem::transmute(m.at(method.target().rva())) };
    text(game_string::with_string(m, number, |s| game_string::written(m, |out| Ok(unsafe { write(out, s, red, green, value) })).map(|(_, v)| v))?)
}

fn decimal(m: &Memory, value: i32, digits: usize) -> GResult<Vec<u8>> {
    let mut buf = [0u8; 64];
    DECIMAL.target().call(m, [buf.as_mut_ptr() as usize, std::ptr::from_ref(&value) as usize, digits, 0])?;
    let end = buf.iter().position(|&c| c == 0).ok_or("unterminated decimal".to_owned())?;
    Ok(buf[..end].to_vec())
}

// The score writer walks an MSVC map in key sequence. Supply a read-only
// right spine with one sentinel, never the list maintained by a GUI row.
#[repr(C)]
#[derive(Default, Clone)]
struct ScoreNode {
    left: usize,
    parent: usize,
    right: usize,
    color: u8,
    sentinel: u8,
    padding: u16,
    country: i32,
    score: i32,
}
fn individual(m: &Memory, war: War, tag: Tag, opponents: &[Tag]) -> GResult<GameText> {
    let mut nodes = vec![ScoreNode::default(); opponents.len() + 1];
    let mut sorted = opponents.to_vec();
    sorted.sort_by_key(|t| t.index());
    let header = nodes.as_mut_ptr() as usize;
    let node = |i: usize| header + i * size_of::<ScoreNode>();
    nodes[0] = ScoreNode { sentinel: 1, left: node(1), parent: node(1), right: node(sorted.len()), ..Default::default() };
    for (i, t) in sorted.iter().enumerate() {
        nodes[i + 1] = ScoreNode {
            left: header,
            parent: node(i),
            right: if i + 1 == sorted.len() { header } else { node(i + 2) },
            country: i32::from(t.index()),
            score: SCORE.target().call(m, [war.addr(), tag.0 as usize, t.0 as usize, 0, 1])? as i32,
            ..Default::default()
        };
    }
    let mut input = Values::<12>::new(m);
    input.put(0x50, &header.to_le_bytes())?;
    input.put(0x58, &sorted.len().to_le_bytes())?;
    text(game_string::written(m, |out| INDIVIDUAL.target().call(m, [input.addr(), out]))?.1)
}

struct Enthusiasm {
    value: i32,
    details: GameText,
}
fn enthusiasm(m: &Memory, c: Country, enemy: Tag) -> GResult<Enthusiasm> {
    use crate::domain::foreign::diplomacy::{BREAKDOWN_CLEAR, BREAKDOWN_KEY, THREAD_BREAKDOWN};
    use eu4_harmony_core_native::objects::{AcceptanceFactor, StructVec};
    let mut scratch = [0u64; 4];
    let list = StructVec::<AcceptanceFactor>::from_addr(THREAD_BREAKDOWN.call(m, [m.at(BREAKDOWN_KEY), scratch.as_mut_ptr() as usize])?)
        .ok_or("missing war factors".to_owned())?;
    BREAKDOWN_CLEAR.call(m, [list.addr()])?;
    let result = (|| -> GResult<Enthusiasm> {
        let value = ENTHUSIASM.target().call(m, [c.addr(), list.addr(), 1, enemy.0 as usize, 0x2d2d2d, 0])? as i32;
        let mut positive = Vec::new();
        let mut negative = Vec::new();
        for factor in list.read(m, 1024)? {
            let penalty = m.u8(factor.addr() + 0x28)? != 0;
            let group = if penalty { &mut negative } else { &mut positive };
            group.extend(factor.text().read(m)?);
            let mut digits = [0u8; 32];
            INT.target().call(m, [factor.value(m)?.wrapping_neg() as usize, digits.as_mut_ptr() as usize])?;
            group.extend(
                game_string::written(m, |s| {
                    append_literal(m, s, if penalty { LOSS } else { FAVORABLE })?;
                    APPEND.target().call(m, [s, digits.as_ptr() as usize])?;
                    append_literal(m, s, FACTOR_END)?;
                    Ok::<_, String>(())
                })?
                .1,
            );
        }
        positive.push(b'\n');
        positive.extend(negative);
        Ok(Enthusiasm { value, details: text(positive)? })
    })();
    BREAKDOWN_CLEAR.call(m, [list.addr()])?;
    result
}

fn side(m: &Memory, ctx: &World, war: War, tags: &[Tag], opponents: &[Tag], opposing: bool) -> GResult<Box<[Participant]>> {
    let high = m.i32(m.at(HIGH_ENTHUSIASM))?;
    let low = m.i32(m.at(LOW_ENTHUSIASM))?;
    tags.iter()
        .enumerate()
        .map(|(i, &tag)| {
            let c = crate::country(m, ctx, tag)?;
            let mut participation = 0i32;
            PARTICIPATION.target().call(m, [war.addr(), std::ptr::from_mut(&mut participation) as usize, tag.0 as usize])?;
            let Enthusiasm { value: enthusiasm, details } = enthusiasm(m, c, opponents[0])?;
            let rating = text(game_string::unformatted(m, rating(enthusiasm, high, low))?)?;
            let forces = Forces::read(m, war, c, tag)?;
            let pair = |at| -> GResult<i32> { Ok(m.i32(c.addr() + at)?.wrapping_add(m.i32(c.addr() + at + 4)?)) };
            let balance = pair(INCOME)?.wrapping_sub(pair(EXPENSE)?);
            let exhaustion = c.war_exhaustion(m)?;
            let stability = c.stability(m)? / 1000;
            let exhaustion_text = colored(m, &EXHAUSTION, exhaustion as f32 / 1000., &decimal(m, exhaustion, 1)?, 5., 3.)?;
            let stability_text = colored(m, &STABILITY, stability as f32, stability.to_string().as_bytes(), -1., 1.)?;
            let mut money = signed(m, balance, 2)?;
            money.push(0xa4);
            let participation_text = percentage(participation)?;
            let record = RECORD.target().call(m, [war.addr(), tag.0 as usize])?;
            let raw = if record == 0 { 0 } else { m.i32(record + 0x18)? };
            let mut values = Values::<{ 0x298 / 8 }>::new(m);
            values.put(0x68, &tag.0.to_le_bytes())?;
            values.put(0x150, &enthusiasm.wrapping_mul(1000).to_le_bytes())?;
            values.string(0x158, &rating)?;
            values.string(0x190, &details)?;
            values.string(0x1d8, &colored(m, &EXHAUSTION, exhaustion as f32 / 1000., &decimal(m, exhaustion, 2)?, 5., 3.)?)?;
            values.string(0x200, &stability_text)?;
            values.string(0x250, &participation_text)?;
            values.string(0x270, &yellow(format!("{}.{}", raw / 1000, raw.unsigned_abs() % 1000 / 100))?)?;
            let name = country_name(m, ctx, tag)?;
            // The two name branches also highlight the map. Ask just their
            // text helper so evaluating a publication cannot move a highlight.
            let shield = Tip { main: name.clone(), delayed: individual(m, war, tag, if i == 0 { opponents } else { &opponents[..1] })? };
            let mut tips = vec![(c"shield", shield.clone()), (c"CountryName", shield)];
            let no_peace = opposing && i != 0 && !peace::separate(m, ctx, tag)?;
            let no_full_ally = i != 0 && FULL_ALLY.target().call(m, [war.addr(), tag.0 as usize, 0])? as u8 == 0;
            for key in [
                c"leader",
                c"no_demand",
                c"no_full_ally",
                c"no_peace",
                c"warCapacityValue",
                c"warExhaustionValue",
                c"StabilityValue",
                c"economyValue",
                c"participationValue",
            ] {
                if key == c"no_peace" && !no_peace {
                    continue;
                }
                tips.push((key, native(m, PARTICIPANT_TIP, values.addr(), key)?));
            }
            Ok(Participant {
                tag,
                name,
                leader: i == 0,
                enthusiasm,
                rating,
                forces,
                exhaustion,
                stability,
                balance,
                participation,
                exhaustion_text,
                stability_text,
                balance_text: text(money)?,
                participation_text,
                tips,
                no_peace,
                no_full_ally,
            })
        })
        .collect()
}

fn battle_numbers(first: Tag, a: &[u8], second: Tag, b: &[u8]) -> Vec<u8> {
    [b"\xa7Y@".as_slice(), &first.letters(), a, b"\xa7! vs @", &second.letters(), b"\xa7Y", b].concat()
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
        let grouped = |n: i64| -> GResult<Vec<u8>> {
            let unit = 1000i32;
            Ok(game_string::written(m, |s| GROUPED.target().call(m, [s, std::ptr::from_ref(&unit) as usize, n as usize]))?.1)
        };
        let attacker = Tag(m.u64(at + 0x20)?);
        let defender = Tag(m.u64(at + 0x98)?);
        let numbers = if attacking {
            battle_numbers(attacker, &grouped(a)?, defender, &grouped(b)?)
        } else {
            battle_numbers(defender, &grouped(b)?, attacker, &grouped(a)?)
        };
        let score = if won { score } else { score.saturating_neg() };
        let mut values = Values::<{ 0x90 / 8 }>::new(m);
        values.put(0x50, &at.to_le_bytes())?;
        values.put(0x58, &[attacking.into(), won.into()])?;
        values.put(0x80, &score.to_le_bytes())?;
        values.put(0x84, &(a as i32).to_le_bytes())?;
        values.put(0x88, &(b as i32).to_le_bytes())?;
        let mut tips = Vec::new();
        for key in [c"land_battle", c"naval_battle", c"BattleName", c"WinOrLoose", c"Numbers", c"battlescore"] {
            tips.push((key, native(m, BATTLE_TIP, values.addr(), key)?));
        }
        let outcome = text(game_string::unformatted(m, if won { "WON" } else { "LOST" })?)?;
        rows.push(Battle {
            index,
            land: g.terrain(m)? & 8 != 0,
            name: text(game_string::read(m, at + RESULT_NAME)?)?,
            numbers: text(numbers)?,
            score,
            tips,
            outcome,
            won,
        });
    }
    Ok(rows.into_boxed_slice())
}

pub(super) fn goal_info(m: &Memory, war: War) -> GResult<Goal> {
    let at = GOAL.target().call(m, [war.addr()])?;
    let mut info = Goal::default();
    if at != 0 {
        let cb = m.call(m.vslot(at, 0x108)?, &[at])?;
        if cb != 0 && cb != m.ptr(m.at(NO_CB))? {
            let mut sprite = b"GFX_".to_vec();
            sprite.extend(game_string::read(m, cb + 0x18)?);
            info.cb = text(sprite)?;
        }
        if m.call(m.vslot(at, GOAL_ACTIVE)?, &[at])? as u8 != 0 {
            info.active = Some(at);
            info.province = m.call(m.vslot(at, 0xd0)?, &[at])? as i32;
        }
    }
    Ok(info)
}
#[derive(Default)]
pub(super) struct Goal {
    pub active: Option<usize>,
    pub cb: GameText,
    pub province: i32,
}

fn can_lead(m: &Memory, ctx: &World, actor: Tag, leader: Tag) -> GResult<bool> {
    let ranked = |tag| -> GResult<bool> {
        let c = crate::country(m, ctx, tag)?;
        Ok(ELIGIBLE.target().call(m, [tag.0 as usize])? as u8 != 0 && m.u8(c.addr() + GLOW_RULE)? != 0)
    };
    Ok(SETTING.call(m, [m.at(crate::domain::governance::RIGHTS)])? as u8 != 0
        && LEADER_RULE.target().call(m, [])? as u8 != 0
        && ranked(actor)?
        && !ranked(leader)?)
}
pub(super) fn assume<'m>(m: &'m Memory, ctx: &World, actor: Tag, enemy: Tag) -> Option<NativeCommand<'m>> {
    let current = negotiation(m, ctx, actor, enemy).ok()?;
    if current.opponents.first() != Some(&enemy) || !can_lead(m, ctx, actor, *current.allies.first()?).ok()? {
        return None;
    }
    NativeCommand::assume_leadership(m, actor, enemy).ok()
}
const COUNTS: [[&CStr; 10]; 2] = [
    [c"ourinf", c"ourart", c"ourcav", c"oursmall", c"ourbig", c"ourtrans", c"ourgal", c"ourtroops_lost", c"ourtroops_attrit", c"ourships_lost"],
    [
        c"enemyinf",
        c"enemyart",
        c"enemycav",
        c"enemysmall",
        c"enemybig",
        c"enemytrans",
        c"enemygal",
        c"enemytroops_lost",
        c"enemytroops_attrit",
        c"enemyships_lost",
    ],
];
fn count_text(m: &Memory, index: usize, value: i64) -> GResult<GameText> {
    if index < 3 && value > 100_000 {
        let scaled = value << 15;
        return text(
            game_string::written(m, |s| LAND_COUNT.target().call(m, [s, std::ptr::from_ref(&scaled) as usize, if value >= 1_000_000 { 2 } else { 0 }]))?.1,
        );
    }
    if (7..9).contains(&index) && value >= 100_000 {
        return text(game_string::written(m, |s| LOSS_COUNT.target().call(m, [s, value as usize, if value >= 1_000_000 { 2 } else { 0 }]))?.1);
    }
    text(value.to_string().into_bytes())
}

fn overview_tips(m: &Memory, ctx: &World, war: War, us: &[Tag], them: &[Tag], view: &mut Overview) -> GResult<()> {
    let enemy = them[0];
    let mut args = Values::<{ 0x400 / 8 }>::new(m);
    args.put(layout::ENEMY, &enemy.0.to_le_bytes())?;
    let hidden = HIDDEN.target().call(m, [])? as u8 != 0;
    for (i, (tags, offset)) in [(us, layout::ALLIES), (them, layout::OPPONENTS)].into_iter().enumerate() {
        let start = tags.as_ptr() as usize;
        let end = start + size_of_val(tags);
        for (n, address) in [start, end, end].into_iter().enumerate() {
            args.put(offset + n * 8, &address.to_le_bytes())?;
        }
        let f = Forces::total(if i == 0 { &view.us } else { &view.them });
        let base = if i == 0 { 0xc8 } else { 0x100 };
        let totals = [
            f.infantry,
            f.artillery,
            f.cavalry,
            f.light,
            f.heavy,
            f.transports,
            f.galleys,
            i64::from(f.losses[0]),
            i64::from(f.losses[1]),
            i64::from(f.losses[2]),
        ];
        for (j, n) in totals.into_iter().enumerate() {
            if j < 3 {
                args.put(base + j * 8, &(n << 15).to_le_bytes())?;
            } else {
                args.put(base + 24 + (j - 3) * 4, &(n as i32).to_le_bytes())?;
            }
        }
        for (j, n) in totals.into_iter().enumerate() {
            if j >= 7 && !view.losses {
                continue;
            }
            let key = COUNTS[i][j];
            let value = if i == 1 && hidden { text(vec![b'?'])? } else { count_text(m, j, n)? };
            view.counts.push((key, value, native(m, layout::WAR_HOVER, args.addr(), key)?));
        }
    }
    for key in [
        c"nameofwar",
        c"waroverview_value",
        c"war_goal",
        c"ticking_war_score",
        c"BattlesHeader",
        c"close",
        c"sort_us_name",
        c"sort_us_war_capacity",
        c"sort_us_war_exhaustion",
        c"sort_us_stability",
        c"sort_us_economy",
        c"sort_us_participation",
        c"war_cb_icon",
    ] {
        if key == c"war_cb_icon" && len(&view.cb) == 0 {
            continue;
        }
        view.tips.push((key, native(m, layout::WAR_HOVER, args.addr(), key)?));
    }
    if let Some(actor) = ctx.player.acting() {
        let c = crate::country(m, ctx, actor)?;
        let mut opposite = 0u64;
        OPPOSITE.target().call(m, [war.addr(), std::ptr::from_mut(&mut opposite) as usize, actor.0 as usize])?;
        let reason = game_string::written(m, |s| CAN_LEAD.target().call(m, [c.addr(), std::ptr::from_ref(&opposite) as usize, s]))?.1;
        view.leadership = can_lead(m, ctx, actor, us[0])?;
        view.tips.push((c"assume_leadership_button", Tip::from(text(reason)?)));
        let (enabled, tip) = peace::offer_check(m, ctx, enemy, |at| {
            args.put(layout::OFFER, &at.to_le_bytes())?;
            Ok((CAN_OFFER.target().call(m, [at, 0, 1])? as u8 != 0, native(m, layout::WAR_HOVER, args.addr(), c"goto_peace_view")?))
        })?;
        view.can_offer = enabled;
        view.tips.push((c"goto_peace_view", tip));
        let mut offer =
            [m.at(layout::SURRENDER_CLASS) as u64, 0x165, actor.0, actor.0, enemy.0, u64::from(ctx.date as u32) * 0x1_0000_0001, u64::from(u32::MAX), 1];
        let at = offer.as_mut_ptr() as usize;
        view.surrender = CAN_SURRENDER.target().call(m, [at, 0, 1])? as u8 != 0;
        let mut reason = game_string::written(m, |s| SURRENDER_TIP.target().call(m, [at, s, 1]))?.1;
        if reason.is_empty() {
            reason = game_string::written(m, |s| DESCRIPTION.target().call(m, [at, s]))?.1;
        }
        view.tips.push((c"goto_unconditional_surrender", Tip::from(text(reason)?)));
    }
    Ok(())
}
pub(super) fn read(m: &Memory, ctx: &World, enemy: Tag) -> GResult<Snapshot> {
    let actor = ctx.player.seen_as();
    for (war, sides) in active(m, ctx)? {
        let attacking = sides.attackers.contains(&actor);
        let (us, them) = if attacking { (&sides.attackers, &sides.defenders) } else { (&sides.defenders, &sides.attackers) };
        if !us.contains(&actor) || !them.contains(&enemy) {
            continue;
        }
        let score = SCORE.target().call(m, [war.addr(), us[0].0 as usize, them[0].0 as usize, 0, 0])?;
        let mut start = 0i32;
        START.target().call(m, [war.addr(), std::ptr::from_mut(&mut start) as usize])?;
        let info = goal_info(m, war)?;
        let mut progress = None;
        let goal = if let Some(goal) = info.active {
            let mut value = 0i32;
            m.call(m.vslot(goal, 0xa0)?, &[goal, std::ptr::from_mut(&mut value) as usize, actor.0 as usize, 0])?;
            progress = Some((value / 10).clamp(0, 100));
            let method = m.vslot(goal, GOAL_NAME)?;
            text(game_string::written(m, |s| m.call(method, &[goal, s]))?.1)?
        } else {
            text(game_string::unformatted(m, "nowargoal")?)?
        };
        let mut ticking = 0i32;
        TICKING.target().call(m, [war.addr(), std::ptr::from_mut(&mut ticking) as usize, actor.0 as usize])?;
        let limit = m.i32(m.at(TICK_LIMIT))?;
        let mut started = game_string::unformatted(m, "STARTED")?;
        started.extend(eu4_harmony_remote::Date(start).ymd().0.to_string().as_bytes());
        let mut overview = Overview {
            started: text(started)?,
            date: ctx.date,
            cb: info.cb,
            goal,
            progress,
            max_score: m.i32(m.at(peace::suggestion::MAX_SCORE))?,
            losses: SETTING.call(m, [m.at(crate::domain::governance::RIGHTS)])? as u8 != 0,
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

            us: side(m, ctx, war, us, them, false)?,
            them: side(m, ctx, war, them, us, true)?,
            battles: history(m, war, attacking)?,
            ..Default::default()
        };
        overview_tips(m, ctx, war, us, them, &mut overview)?;
        return Ok(Snapshot::War(Box::new(overview)));
    }
    Ok(Snapshot::War(Box::default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn war_strip_follows_enemy_leaders_in_list_order() {
        use eu4_harmony_core_native::{
            objects::{list, CountryRelation},
            test_image::{Image, Object},
        };
        extern "C" fn lookup(relation: *const usize) -> usize {
            unsafe { *relation }
        }
        let image = Image::new();
        image.function(RELATION_WAR.rva(), lookup as *const ());
        let m = image.memory();
        let war = || Object::new(0x90).u64(0, m.at(classes::WAR) as u64);
        let tag = |index: u64| index << 32;
        let first = war().vector(War::ATTACKERS, &[tag(1)]).vector(War::DEFENDERS, &[tag(2), tag(3)]);
        let second = war().vector(War::ATTACKERS, &[tag(4)]).vector(War::DEFENDERS, &[tag(1)]);
        let relation = CountryRelation::SIZE / 8;
        let mut relations = vec![0; 5 * relation];
        relations[2 * relation] = first.at() as u64;
        relations[3 * relation] = first.at() as u64;
        relations[4 * relation] = second.at() as u64;
        let node = |id| Object::new(list::NODE_SIZE).u64(list::ITEM, tag(id));
        let enemies = node(3).points_to(list::NEXT, node(4).points_to(list::NEXT, node(2)));
        let country = Object::new(0x1c00).vector(Country::RELATIONS, &relations).points_to(0x1b88, enemies);
        let rows = strip_wars(m, Country::from_addr(country.at()).unwrap()).unwrap();
        assert_eq!(rows.iter().map(|r| r.leaders.enemy.0).collect::<Vec<_>>(), [tag(4), tag(2)]);
        assert_eq!(rows[1].opponents, [Tag(tag(2)), Tag(tag(3))]);
    }

    #[test]
    fn truncated_participation_and_colored_battle() {
        for (value, expected) in [(637, 63), (199, 19), (800, 80)] {
            assert_eq!(percentage(value).unwrap(), yellow(format!("{expected}%")).unwrap());
        }
        assert_eq!(battle_numbers(Tag(0x393043), b"16,000", Tag(0x524f45), b"9,000"), b"\xa7Y@C0916,000\xa7! vs @EOR\xa7Y9,000");
    }
}
