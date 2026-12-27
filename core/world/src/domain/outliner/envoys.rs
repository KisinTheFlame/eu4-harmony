//! Envoy pool membership, mission presentation and command identity.
use super::*;
use crate::domain::alerts::ReadTradeNode;
use eu4_harmony_core_native::objects::{Construction, RouteOptions};

static DIPLOMAT_INFO: CheckedCall<3> = CheckedCall::direct(0x12bd1e1, "e8 ba 01 00 00", "Diplomatic mission target and progress");
static FREE: CheckedCall<3> = CheckedCall::direct(0x12bd18e, "e8 ad 2c 44 ff", "Available diplomat status");
static TRADE: CheckedCall<2> = CheckedCall::direct(0x12b09f3, "e8 58 e0 00 00", "Merchant collection or transfer");
static POLICY: CheckedCall<2> = CheckedCall::direct(0x12b09a0, "e8 db ba 8a ff", "Active trade policy");
static ACTION: CheckedCall<2> = CheckedCall::direct(0x12bcbae, "e8 5d 06 0a ff", "Create the diplomat's action for its title");
static ACTIVITY: CheckedCall<3> = CheckedCall::direct(0x12b0fc0, "e8 ab e6 44 ff", "Envoy activity tooltip");
const DIPLOMAT_TIP: GameFunction<3> = GameFunction::at(0x12bbeb0);
use super::merchants::ENVOY_ID as ID;
use crate::envoys::{AUTOMATION, JOB};
const NAME: usize = 0x20;
const MISSION: usize = 0xa8;

pub(super) fn points() -> Vec<Point> {
    vec![
        DIPLOMAT_INFO.point(),
        FREE.point(),
        TRADE.point(),
        POLICY.point(),
        ACTION.point(),
        ACTIVITY.point(),
        Point::keep(DIPLOMAT_TIP, "48 89 5c 24 10 55 56 57 41 54 41 55 41 56 41 57", "Diplomat tooltip text"),
        Point::keep(0x12bbf28, "45 8b 84 24 08 01 00 00", "Diplomat tooltip ID").uses(&[0x108]),
        Point::keep(0x12bbf6c, "4d 8b 9c 24 00 01 00 00", "Diplomat tooltip envoy").uses(&[0x100]),
        Point::keep(0x128f09c, "8b 47 44", "Outliner envoy number").uses(&[ID]),
        Point::keep(0x12bcb4a, "48 83 c2 20", "Envoy name").uses(&[NAME]),
        Point::keep(0x12b094f, "49 8b 40 10 48 85 c0 74 06 48 8b 48 38", "Envoy job and destination").uses(&[JOB, Construction::PROVINCE]),
        Point::keep(0x12bcba8, "8b 88 a8 00 00 00", "Diplomatic action type").uses(&[MISSION]),
        Point::keep(0x12bcbbc, "ff 92 a8 00 00 00", "Diplomatic action title predicate").uses(&[0xa8]),
        Point::keep(0x12bcbe4, "4c 8b 81 e8 00 00 00", "Diplomatic action localisation key").uses(&[0xe8]),
        Point::keep(0x12bccfc, "48 8b 06 ba 01 00 00 00 48 8b ce ff 10", "Delete temporary diplomatic action"),
        Point::keep(0x12bcdf2, "48 8b 82 98 14 00 00 41 8b d4 4c 63 50 34", "Diplomat automation entries").uses(&[AUTOMATION, 0x34]),
        Point::keep(0x12bce08, "48 8b 40 28 48 83 c0 10", "Automation envoy ID").uses(&[0x28, 0x10]),
        Point::keep(0x12bce1a, "48 83 c0 28", "Diplomat automation stride").uses(&[0x28]),
        Point::keep(0x12bc868, "ff 50 70", "Recallable diplomatic assignment").uses(&[0x70]),
        Point::keep(0x12b09aa, "8b 50 50 83 c2 12", "Trade policy icon").uses(&[0x50, 0x12]),
        Point::keep(0x12b1076, "48 8b 4a 10 48 8b 01 ff 90 b0 00 00 00", "Traveling merchant destination").uses(&[JOB, 0xb0]),
    ]
}

fn automated(m: &Memory, c: Country, id: u32) -> GResult<bool> {
    let rules = m.ptr(c.addr() + AUTOMATION)?;
    if rules == 0 {
        return Ok(false);
    }
    let data = m.ptr(rules + 0x28)?;
    for n in 0..containers::bounded(m.i32(rules + 0x34)?, MAX_ITEMS)? {
        if m.u32(data + n * 0x28 + 0x10)? == id {
            return Ok(true);
        }
    }
    Ok(false)
}

fn diplomat_key(m: &Memory, c: Country, envoy: usize, province: ProvinceId) -> GResult<Target> {
    let id = m.u32(envoy + ID)?;
    let job = m.ptr(envoy + JOB)?;
    let mission =
        if job != 0 && m.u8(envoy + pool::AWAY)? == 2 && m.call(m.vslot(job, 0x70)?, &[job])? as u8 == 1 { Some(m.u32(job + MISSION)?) } else { None };
    Ok(Target::Diplomat { id, province, mission, automated: automated(m, c, id)? })
}

pub(super) fn recall(m: &Memory, c: Country, target: Target, tag: &str) -> GResult<Option<String>> {
    let Target::Diplomat { id, .. } = target else { return Ok(None) };
    for envoy in pool::published_entries(m, c, Kind::Diplomat)? {
        if envoy == 0 || m.u32(envoy + ID)? != id || m.call(m.vslot(envoy, 0x40)?, &[envoy])? as u8 == 0 {
            continue;
        }
        let Some(p) = destination(m, c, envoy, Kind::Diplomat)? else { continue };
        let Some(province) = province_id(m, p)? else { continue };
        if diplomat_key(m, c, envoy, province)? != target {
            return Ok(None);
        }
        return Ok(match target {
            Target::Diplomat { automated: true, .. } => Some(format!(r#"automate_diplomat_command={{ country="{tag}" rule=-1 envoy={id} value=no }}"#)),
            Target::Diplomat { mission: Some(_), .. } => Some(format!(r#"cancel_diplomat={{ country="{tag}" envoy={id} }}"#)),
            _ => None,
        });
    }
    Ok(None)
}

fn destination(m: &Memory, c: Country, envoy: usize, kind: Kind) -> GResult<Option<Province>> {
    let job = m.ptr(envoy + JOB)?;
    if job == 0 {
        return Ok(c.capital(m)?);
    }
    if kind == Kind::Merchant && m.u8(envoy + pool::AWAY)? == 1 {
        return Ok(Province::from_addr(m.call(m.vslot(job, 0xb0)?, &[job])?));
    }
    Ok(Province::from_addr(m.ptr(job + Construction::PROVINCE)?))
}

fn mission_title(m: &Memory, job: usize) -> GResult<Option<Vec<u8>>> {
    let action = ACTION.target().call(m, [m.u32(job + MISSION)? as usize, 0])?;
    if action == 0 {
        return Ok(None);
    }
    let result = (|| {
        if m.call(m.vslot(action, 0xa8)?, &[action])? as u8 != 0 {
            return Ok(None);
        }
        let mut key = game_string::written(m, |out| m.call(m.vslot(action, 0xe8)?, &[action, out]))?.1;
        key.extend_from_slice(b"TITLE\0");
        Ok(Some(game_string::localized(m, key.as_ptr() as usize)?))
    })();
    m.call(m.vslot(action, 0)?, &[action, 1])?;
    result
}

// This provider reads only these two fields of its receiver. It resolves
// the ID in the current pool and writes two caller-owned game strings.
#[repr(C)]
struct DiplomatHover {
    unused: [u8; 0x100],
    envoy: usize,
    id: u32,
}
const _: () = assert!(std::mem::offset_of!(DiplomatHover, id) == 0x108);

fn diplomat_tip(m: &Memory, envoy: usize, id: u32) -> GResult<[GameText; 2]> {
    let receiver = DiplomatHover { unused: [0; 0x100], envoy, id };
    let mut strings = [game_string::empty(), game_string::empty()];
    let at = strings.as_mut_ptr() as usize;
    let delayed = strings[1].as_ptr() as usize;
    let result = (|| {
        DIPLOMAT_TIP.call(m, [&raw const receiver as usize, 0, at])?;
        Ok([text(game_string::read(m, at)?)?, text(game_string::read(m, delayed)?)?])
    })();
    let first = game_string::destroy_checked(m, at);
    game_string::destroy_checked(m, delayed)?;
    first?;
    result
}

fn activity(m: &Memory, envoy: usize) -> GResult<GameText> {
    text(game_string::written(m, |out| ACTIVITY.target().call(m, [envoy, out, RouteOptions::NO_TAG as usize]))?.1)
}

fn days(m: &Memory, ctx: &World, job: usize) -> GResult<Vec<u8>> {
    let days = m.i32(job + Construction::END)?.div_euclid(24).saturating_sub(ctx.date.div_euclid(24)).max(0);
    Ok(game_string::localized_with(m, c"OUTLINER_NUM_DAYS".as_ptr() as usize, &[(c"NUM", days.to_string().as_bytes())])?)
}

impl Capture {
    pub(super) fn assignments(&mut self, m: &Memory, ctx: &World, c: Country) -> GResult<()> {
        for kind in [Kind::Diplomat, Kind::Merchant] {
            for envoy in pool::published_entries(m, c, kind)? {
                if envoy == 0 || m.call(m.vslot(envoy, 0x40)?, &[envoy])? as u8 == 0 {
                    continue;
                }
                let status = m.u8(envoy + pool::AWAY)?;
                let job = m.ptr(envoy + JOB)?;
                let id = m.u32(envoy + ID)?;
                let name = text(game_string::read(m, envoy + NAME)?)?;
                let Some(p) = destination(m, c, envoy, kind)?.or(c.capital(m)?) else { continue };
                let Some(province) = province_id(m, p)? else { continue };
                let mut label = name.as_bytes().to_vec();
                let mut frame = 0;
                let mut confirm = None;
                let (category, target, left, info, tooltip, delayed) = if kind == Kind::Diplomat {
                    let target = diplomat_key(m, c, envoy, province)?;
                    let automated = matches!(target, Target::Diplomat { automated: true, .. });
                    let mut color = None;
                    let info = match status {
                        1 if job != 0 => {
                            label = game_string::localized(m, c"RETURNING".as_ptr() as usize)?;
                            days(m, ctx, job)?
                        }
                        2 if job != 0 => {
                            if let Some(title) = mission_title(m, job)? {
                                label = title;
                                color = Some(b'Y');
                            }
                            let mut progress = 0i32;
                            game_string::written(m, |out| DIPLOMAT_INFO.target().call(m, [out, envoy, &raw mut progress as usize]))?.1
                        }
                        _ => game_string::written(m, |out| FREE.target().call(m, [envoy, out, c.addr()]))?.1,
                    };
                    if automated {
                        color = Some(b'G');
                    }
                    if let Some(color) = color.filter(|_| !label.is_empty()) {
                        label = [&[0xa7, color][..], &label, b"\xa7!"].concat();
                    }
                    if !automated && matches!(target, Target::Diplomat { mission: Some(_), .. }) {
                        confirm = Some(super::super::ConfirmPrompt {
                            title: text(game_string::localized(m, c"CANCEL_DIPLOMAT_DIALOG_TITLE".as_ptr() as usize)?)?,
                            body: text(game_string::localized_with(
                                m,
                                c"CANCEL_DIPLOMAT_DIALOG_DESC".as_ptr() as usize,
                                &[(c"ACTIVITY", activity(m, envoy)?.as_bytes())],
                            )?)?,
                        });
                    }
                    let [main, delayed] = diplomat_tip(m, envoy, id)?;
                    let left = if Some(p) != c.capital(m)? && p.owner(m)?.normal() { Open::Diplomacy(p.owner(m)?) } else { Open::Center(province) };
                    (DiplomacyConstructions, target, left, info, main, delayed)
                } else {
                    let node = p.trade_node(m)?;
                    let left = match node {
                        Some(n) => TradeNodeId::identify(m, ctx.world, n.addr())?.map(Open::Trade),
                        None => None,
                    }
                    .unwrap_or(Open::Center(province));
                    let target = if status == 2 && job != 0 { Target::Envoy { province, id } } else { Target::Available { province, id } };
                    let info = match (status, node) {
                        (1, _) if job != 0 => days(m, ctx, job)?,
                        (2, Some(node)) => {
                            let policy = POLICY.target().call(m, [node.addr(), ctx.player.seen_as().0 as usize])?;
                            if policy != 0 {
                                frame = m.i32(policy + merchants::POLICY_INDEX)?.saturating_add(18) as u8;
                            }
                            label = game_string::written(m, |out| TRADE.target().call(m, [out, envoy]))?.1;
                            match node.definition(m)? {
                                Some(d) => d.name().read(m)?,
                                None => Vec::new(),
                            }
                        }
                        _ => game_string::localized(m, c"ENVOY_FREE".as_ptr() as usize)?,
                    };
                    (MerchantConstructions, target, left, info, activity(m, envoy)?, GameText::empty())
                };
                let key = OutlinerRowKey { category, target };
                if self.keys.contains(&key) {
                    continue;
                }
                self.push(category, target, text(label)?, text(info)?, None, left)?;
                self.decorate(key, name, frame);
                let row = self.rows[index(category)].last_mut().unwrap();
                self.bytes -= row.bytes();
                row.tooltip = tooltip;
                row.delayed = delayed;
                row.confirmation = confirm;
                self.bytes += row.bytes();
                if self.bytes > MAX_BYTES {
                    return Err("outliner publication exceeds its limit".to_string().into());
                }
            }
        }
        self.colonists(m, ctx, c)
    }
}
