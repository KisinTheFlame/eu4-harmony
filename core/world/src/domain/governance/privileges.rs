//! Estate privileges use two descriptions. The estate shows the consequences
//! of revoking one, while the picker describes it and its separate impacts.
use super::{estates as e, *};
use crate::{
    conditions,
    domain::{CheckedCall, HOURS_PER_YEAR},
    economy::{localized, Value},
};
pub use eu4_harmony_core_domain::governance::privileges::{Impact, PickerRow, Privilege};
use eu4_harmony_core_native::{
    containers,
    objects::{EstateEntry, ModifierType, StructVec},
    points::GameFunction,
};

const SPRITE: usize = 0x38;
const EFFECTS_BEGIN: usize = 0x68;
const EFFECTS_END: usize = 0x70;
const COOLDOWN: usize = 0x7d8;
const LOYALTY: usize = 0x850;
const INFLUENCE: usize = 0x854;
const LAND: usize = 0x858;
const ABSOLUTISM: usize = 0x85c;
const MAX_ABSOLUTISM_OFFSET: usize = 0x6720;
const GRANT_PRIVILEGE_COST: usize = 0x233e4d8;
const NAME: GameFunction<4> = GameFunction::at(0x729f80);
const DESCRIPTION: GameFunction<4> = GameFunction::at(0x72a250);
// The four inputs are in registers. The callee also writes a temporary
// at entry RSP + 0x28, so reserve the fifth argument's space.
const SUMMARY: GameFunction<5> = GameFunction::at(0x72a5e0);
const MODIFIERS: GameFunction<5> = GameFunction::at(0x72ad00);
const EFFECTS: GameFunction<6> = GameFunction::at(0x72ca00);
const HAS_MODIFIERS: GameFunction<2> = GameFunction::at(0x72d030);
const REVOKE_LOYALTY_COST: GameFunction<2> = GameFunction::at(0x37da20);
static LOYALTY_TYPE: CheckedCall<2> = CheckedCall::direct(0x10971a8, "e8 63 d2 68 ff", "estate loyalty modifier index");
static INFLUENCE_TYPE: CheckedCall<2> = CheckedCall::direct(0x1097936, "e8 65 cb 68 ff", "estate influence modifier index");
static DATE: CheckedCall<2> = CheckedCall::direct(0x109696d, "e8 ae e2 64 ff", "privilege cooldown date");

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xf25d7f, "48 83 c2 38 ff 90 b0 02 00 00", "estate privilege sprite").uses(&[SPRITE]),
        Point::keep(0x1097627, "48 8b 41 70 48 2b 41 68", "privilege effects range").uses(&[EFFECTS_END, EFFECTS_BEGIN]),
        Point::keep(0x1096929, "41 8b 86 d8 07 00 00 85 c0 0f 8e 04 01 00 00 69 c0 38 22 00 00", "privilege cooldown in years")
            .uses(&[COOLDOWN, HOURS_PER_YEAR]),
        Point::keep(0x109718c, "8b 90 50 08 00 00", "privilege loyalty change").uses(&[LOYALTY]),
        Point::keep(0x109791e, "8b 90 54 08 00 00", "privilege influence change").uses(&[INFLUENCE]),
        Point::keep(0x109769f, "8b 88 58 08 00 00", "privilege land change").uses(&[LAND]),
        Point::keep(0x1097880, "8b 88 5c 08 00 00", "privilege maximum absolutism change").uses(&[ABSOLUTISM]),
        Point::keep(0x1097891, "48 81 c1 20 67 00 00", "maximum absolutism modifier record").uses(&[MAX_ABSOLUTISM_OFFSET]),
        Point::keep(NAME, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55", "privilege name in country scope"),
        Point::keep(DESCRIPTION, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55", "privilege description in country scope"),
        Point::keep(SUMMARY, "4c 89 4c 24 20 4c 89 44 24 18 48 89 54 24 10 48 89 4c 24 08 55", "granted privilege summary"),
        Point::keep(MODIFIERS, "4c 89 4c 24 20 48 89 54 24 10 48 89 4c 24 08 55", "privilege modifiers for the picker"),
        Point::keep(EFFECTS, "48 89 5c 24 08 48 89 54 24 10 55 56 57 41 54 41", "describe privilege effects"),
        Point::keep(HAS_MODIFIERS, "40 53 48 83 ec 20 83 b9 0c 02 00 00 00 48 8b d9", "test active privilege modifiers"),
        Point::keep(REVOKE_LOYALTY_COST, "40 53 48 83 ec 20 48 8b da 48 81 c1 c0 28 00 00", "estate loyalty cost of revoking a privilege"),
        Point::keep(0x1098343, "69 3d 8b 61 2a 01 e8 03 00 00", "crown land cost of granting a privilege").uses(&[GRANT_PRIVILEGE_COST]),
        LOYALTY_TYPE.point(),
        INFLUENCE_TYPE.point(),
        DATE.point(),
    ]
}

struct Picker<'a> {
    m: &'a Memory,
    country: &'a Ctx,
    entry: EstateEntry,
    estate: &'a GameText,
    loyalty: ModifierType,
    influence: ModifierType,
    absolutism: ModifierType,
}

impl Picker<'_> {
    fn impacts(&self, at: usize) -> GResult<[Impact; 4]> {
        let m = self.m;
        let changed = |key, amount| localized(m, key, [(c"ESTATE", Value::Text(self.estate.as_bytes())), (c"VAL", Value::Fixed(amount))]);
        let unchanged = |name: GameText| loc(m, c"PRIVILEGE_NO_CHANGE", &[(c"WHAT", name.as_bytes())]);
        let stat = |def| stats::name(m, def, self.country.player).and_then(unchanged);
        let texture = |def: ModifierType| text([b"gfx/interface/ideas_EU4/".as_slice(), &def.key().read(m)?, b".dds"].concat());
        let loyalty = m.i32(at + LOYALTY)?;
        let influence = m.i32(at + INFLUENCE)?;
        let land = m.i32(at + LAND)?;
        let absolutism = m.i32(at + ABSOLUTISM)?;
        Ok([
            Impact {
                value: localized(m, c"ESTATES_PRIVILEGES_LOYALTY_VALUE", [(c"VALUE", Value::Fixed(loyalty))])?,
                tooltip: if loyalty == 0 { stat(self.loyalty)? } else { changed(c"PRIVILEGE_LOYALTY_CHANGE", loyalty)? },
                texture: texture(self.loyalty)?,
            },
            Impact {
                value: localized(m, c"ESTATES_PRIVILEGES_INFLUENCE_VALUE", [(c"VALUE", Value::Fixed(influence))])?,
                tooltip: if influence == 0 { stat(self.influence)? } else { changed(c"PRIVILEGE_INFLUENCE_CHANGE", influence)? },
                texture: texture(self.influence)?,
            },
            Impact {
                // The label reports the crown's share, the tooltip the estate's.
                value: localized(m, c"ESTATES_PRIVILEGES_LANDSHARE_VALUE", [(c"VALUE", Value::Fixed(land.wrapping_neg()))])?,
                tooltip: if land == 0 {
                    unchanged(local(m, "CROWNLAND")?)?
                } else {
                    let direction = local(m, if land > 0 { "LOSE" } else { "GAIN" })?;
                    localized(m, c"PRIVILEGE_LANDSHARE_CHANGE", [(c"DIR", Value::Text(direction.as_bytes())), (c"VAL", Value::Fixed(land))])?
                },
                texture: GameText::empty(),
            },
            Impact {
                value: localized(m, c"ESTATES_PRIVILEGES_MAX_ABSOLUTISM_VALUE", [(c"VALUE", Value::Fixed(absolutism))])?,
                tooltip: if absolutism == 0 {
                    stat(self.absolutism)?
                } else {
                    localized(m, c"PRIVILEGE_MAX_ABSOLUTISM_CHANGE", [(c"VAL", Value::Fixed(absolutism))])?
                },
                texture: GameText::empty(),
            },
        ])
    }

    fn row(&self, at: usize, name: &[u8], description: GameText, action: Action) -> GResult<Box<PickerRow>> {
        let m = self.m;
        let mut scope = conditions::Scope::new(m, self.country.player, 0)?;
        // The two picker columns are also their delayed tooltips.
        let modifiers = if HAS_MODIFIERS.call(m, [at, scope.address()])? as u8 == 0 {
            local(m, "ESTATE_PRIVILEGE_NO_MODIFIERS")?
        } else {
            text(game_string::written(m, |out| MODIFIERS.call(m, [at, out, scope.address(), self.entry.addr(), 0]))?.1)?
        };
        let effects = if m.ptr(at + EFFECTS_END)?.saturating_sub(m.ptr(at + EFFECTS_BEGIN)?) < size_of::<usize>() {
            local(m, "ESTATE_PRIVILEGE_NO_EFFECTS")?
        } else {
            text(game_string::written(m, |out| EFFECTS.call(m, [at, out, scope.address(), at, 1, 0]))?.1)?
        };
        let years = m.i32(at + COOLDOWN)?;
        let cooldown = if years > 0 {
            let expires = self.country.date.wrapping_add(years.wrapping_mul(HOURS_PER_YEAR as i32));
            let (_, date) = game_string::written(m, |out| DATE.target().call(m, [(&raw const expires) as usize, out]))?;
            loc(m, c"ESTATE_PRIVILEGE_COOLDOWN", &[(c"DATE", &date)])?
        } else {
            GameText::empty()
        };
        Ok(Box::new(PickerRow {
            title: loc(m, c"ESTATE_PICKER_PRIVILEGE_TITLE", &[(c"PRIVILEGE", name)])?,
            description,
            modifiers,
            effects,
            cooldown,
            action,
            impacts: self.impacts(at)?,
        }))
    }

    fn grant_action(&self, at: usize, estate_id: usize, id: usize, name: &[u8], summary: &mut Option<Vec<u8>>) -> GResult<Action> {
        let m = self.m;
        let tag = self.country.player;
        let (can, reasons) = game_string::written(m, |out| e::CAN_GRANT.call(m, [self.entry.addr(), (&raw const tag.0) as usize, at, out]))?;
        let enabled = can as u8 != 0;
        let button = if enabled { local(m, "GRANT_PRIVILEGE_DESC")? } else { loc(m, c"CANNOT_GRANT_PRIVILEGE", &[(c"REASON", &reasons)])? };
        let mut act = action(enabled, button, e::written("grant_privilege", tag, estate_id, id))?;
        if enabled {
            let effect = match summary {
                Some(s) => s.as_slice(),
                None => {
                    let mut scope = conditions::Scope::new(m, tag, 0)?;
                    let (_, s) = game_string::written(m, |out| SUMMARY.call(m, [at, out, scope.address(), self.entry.addr(), 0]))?;
                    summary.insert(s).as_slice()
                }
            };
            let cost = m.i32(m.at(GRANT_PRIVILEGE_COST))?.wrapping_mul(1000);
            let key = if cost != 0 { c"CONFIRM_GRANT_PRIVILEGE_DESC" } else { c"CONFIRM_GRANT_PRIVILEGE_DESC_NO_COST" };
            act.confirm = Some(crate::domain::ConfirmPrompt::country_message(
                local(m, "CONFIRM_GRANT_PRIVILEGE_TITLE")?,
                localized(
                    m,
                    key,
                    [
                        (c"PRIVILEGE", Value::Text(name)),
                        (c"ESTATE", Value::Text(self.estate.as_bytes())),
                        (c"COST", Value::Fixed(cost)),
                        (c"EFFECT", Value::Text(effect)),
                    ],
                )?,
            ));
        }
        Ok(act)
    }

    fn capture(&self, at: usize, estate_id: usize, granted: bool, visible: bool) -> GResult<Privilege> {
        let m = self.m;
        let tag = self.country.player;
        let id = e::privilege_index(m, at)?;
        let format = |f: GameFunction<4>| {
            game_string::with_string(m, self.estate.as_bytes(), |estate| {
                game_string::written(m, |out| f.call(m, [at, out, tag.0 as usize, estate])).map(|(_, s)| s)
            })
        };
        let name = format(NAME)?;
        let description = format(DESCRIPTION)?;
        let heading = [b"\xa7Y".as_slice(), &name, b"\xa7!\n"].concat();
        let mut summary = None;
        let (act, granted_tip, picker) = if granted {
            let (can, reasons) = game_string::written(m, |out| e::CAN_REVOKE.call(m, [self.entry.addr(), tag.0 as usize, at, 0, out]))?;
            let enabled = can as u8 != 0;
            let button = if enabled { local(m, "REVOKE_PRIVILEGE_DESC")? } else { loc(m, c"CANNOT_REVOKE_PRIVILEGE", &[(c"REASON", &reasons)])? };
            let mut scope = conditions::Scope::new(m, tag, 0)?;
            let (_, effect) = game_string::written(m, |out| SUMMARY.call(m, [at, out, scope.address(), self.entry.addr(), 0]))?;
            let mut main = heading.clone();
            main.extend_from_slice(&effect);
            main.extend(game_string::written(m, |out| EFFECTS.call(m, [at, out, scope.address(), at, 0, 1]))?.1);
            if !reasons.is_empty() {
                main.extend_from_slice(local(m, "TO_REVOKE_PRIVILEGE_INTRO")?.as_bytes());
                main.push(b'\n');
                main.extend_from_slice(&reasons);
            }
            let granted_tip = Tip::new(text(main)?, text(&description)?);
            let mut act = action(enabled, button, e::written("revoke_privilege", tag, estate_id, id))?;
            if enabled {
                let mut val = 0i32;
                REVOKE_LOYALTY_COST.call(m, [self.country.country.addr(), &raw mut val as usize])?;
                act.confirm = Some(crate::domain::ConfirmPrompt::country_message(
                    local(m, "CONFIRM_REVOKE_PRIVILEGE_TITLE")?,
                    localized(
                        m,
                        c"CONFIRM_REVOKE_PRIVILEGE_DESC",
                        [
                            (c"PRIVILEGE", Value::Text(&name)),
                            (c"ESTATE", Value::Text(self.estate.as_bytes())),
                            (c"EFFECT", Value::Text(&effect)),
                            (c"VAL", Value::Fixed(val)),
                        ],
                    )?,
                ));
            }
            summary = Some(effect);
            let picker = if visible {
                let picker_act = self.grant_action(at, estate_id, id, &name, &mut summary)?;
                Some(self.row(at, &name, text([&heading[..], &description].concat())?, picker_act)?)
            } else {
                None
            };
            (act, granted_tip, picker)
        } else {
            let act = self.grant_action(at, estate_id, id, &name, &mut summary)?;
            let picker = if visible { Some(self.row(at, &name, text([&heading[..], &description].concat())?, act.clone())?) } else { None };
            (act, Tip::default(), picker)
        };
        Ok(Privilege { id, name: text(name)?, sprite: text(game_string::read(m, at + SPRITE)?)?, action: act, granted_tip, granted, picker })
    }
}

pub(super) fn capture(m: &Memory, c: &Ctx, entry: EstateEntry, estate: &GameText, id: usize, granted: &[usize]) -> GResult<Box<[Privilege]>> {
    let def = entry.estate(m)?;
    let tag = (&raw const c.player.0) as usize;
    let table = StructVec::<ModifierType>::from_addr(m.at(ModifierType::TYPES)).ok_or_else(|| "missing modifier types".to_string())?;
    let record = |index| table.get(m, index, containers::MOST)?.ok_or_else(|| "missing estate modifier type".to_string());
    let picker = Picker {
        m,
        country: c,
        entry,
        estate,
        loyalty: record(LOYALTY_TYPE.target().call(m, [def, tag])? as u32 as usize)?,
        influence: record(INFLUENCE_TYPE.target().call(m, [def, tag])? as u32 as usize)?,
        absolutism: record(MAX_ABSOLUTISM_OFFSET / ModifierType::SIZE)?,
    };
    let mut rows = Vec::new();
    for at in containers::array(m, def + e::ESTATE_PRIVILEGES, e::MOST)? {
        let has = granted.contains(&at);
        // The picker tests is_valid even for a privilege already on the estate.
        let visible = conditions::holds(m, at + e::IS_VALID, c.player, 0)?;
        if has || visible {
            rows.push(picker.capture(at, id, has, visible)?);
        }
    }
    Ok(rows.into_boxed_slice())
}
