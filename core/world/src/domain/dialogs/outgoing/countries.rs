//! Third countries chosen for diplomatic actions. A stale choice must
//! still occur in the recipient's current list before a command is made.
use super::*;
use eu4_harmony_core_native::containers;
const COUNTRY_OPTIONS: usize = 0x1d20;
const COUNTRY_TOTAL: usize = 0x1d2c;
static INCLUDE: CheckedCall<3> = CheckedCall::direct(0x1082d26, "e8 85 48 4d ff", "eligible relations targets");
static ENABLE: CheckedCall<3> = CheckedCall::direct(0x1082e82, "e8 c9 47 4d ff", "relations target availability");
pub(super) fn points() -> Vec<Point> {
    vec![
        INCLUDE.point(),
        ENABLE.point(),
        Point::keep(0x1082ca1, "48 8b 88 20 1d 00 00 48 89 4d ef 48 63 80 2c 1d 00 00", "countries for diplomatic relations")
            .uses(&[COUNTRY_OPTIONS, COUNTRY_TOTAL]),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Picker {
    Ally,
    Relations,
    Enforce,
    Intervene,
}
impl Picker {
    pub(super) fn for_token(token: u32) -> Option<Self> {
        match token {
            0x3375 | 0x3bcb => Some(Self::Ally),
            0x3bcd => Some(Self::Relations),
            0x2dda => Some(Self::Enforce),
            0x343e => Some(Self::Intervene),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub tag: Tag,
    pub name: GameText,
    pub enabled: bool,
    pub reason: GameText,
}

pub(super) fn choices(m: &Memory, world: &World, recipient: Country, key: &Action, picker: Picker, action: DiplomaticAction) -> GResult<Box<[Candidate]>> {
    let mut rows = Vec::new();
    match picker {
        Picker::Ally => {
            for tag in recipient.allies().read(m, 32768)? {
                if tag.normal() && tag != key.sender() {
                    rows.push(Candidate { tag, name: country_name(m, world, tag)?, enabled: true, reason: GameText::empty() });
                }
            }
        }
        Picker::Relations => {
            let data = m.ptr(world.world.addr() + COUNTRY_OPTIONS)?;
            let count = containers::bounded(m.i32(world.world.addr() + COUNTRY_TOTAL)?, 32768)?;
            for i in 0..count {
                let tag = Tag(m.u64(data + i * 8)?);
                if !tag.normal() || tag == key.sender() || INCLUDE.target().call(m, [key.from as usize, key.to as usize, tag.0 as usize])? as u8 == 0 {
                    continue;
                }
                let (enabled, reason) = game_string::written(m, |out| ENABLE.target().call(m, [key.from as usize, tag.0 as usize, out]))?;
                rows.push(Candidate { tag, name: country_name(m, world, tag)?, enabled: enabled as u8 != 0, reason: text(reason)? });
            }
            rows.sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()).then(a.tag.0.cmp(&b.tag.0)));
        }
        Picker::Enforce | Picker::Intervene => {
            for (tag, _) in war::opponents(m, world, Tag(key.to))? {
                if tag.normal() && tag != key.sender() && !rows.iter().any(|c| c.tag == tag) {
                    let (enabled, reason) = if picker == Picker::Intervene {
                        // This is the panel's private action copy. The selected tag
                        // replaces the trial value before the action is evaluated.
                        m.write(action.addr() + DETAILS, &tag.0.to_le_bytes())?;
                        let (ok, why) = game_string::written(m, |out| m.call(action.vslot(m, VALID)?, &[action.addr(), out, 0]))?;
                        let ok = ok as u8 != 0;
                        (ok, if ok { GameText::empty() } else { text(why)? })
                    } else {
                        (true, GameText::empty())
                    };
                    rows.push(Candidate { tag, name: country_name(m, world, tag)?, enabled, reason });
                }
            }
            if picker == Picker::Intervene {
                m.write(action.addr() + DETAILS, &Tag::NONE.0.to_le_bytes())?;
                rows.sort_by_key(|c| (!c.enabled, c.tag.index()));
            }
        }
    }
    Ok(rows.into_boxed_slice())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn choice_storage_includes_names_and_reasons() {
        let name = GameText::from_bytes("A").unwrap();
        let reason = GameText::from_bytes("B C").unwrap();
        let country = Candidate { tag: Tag(3), name: name.clone(), enabled: false, reason };
        let claim = Claim { province: ProvinceId::new(1).unwrap(), name, development: 8 };
        let verdict = Verdict { claims: Box::new([claim]), candidates: Box::new([country]), ..Verdict::default() };
        assert_eq!(Snapshot::Action(Box::new(verdict)).variable_bytes(), size_of::<Verdict>() + size_of::<Candidate>() + size_of::<Claim>() + 5);
        assert_ne!(Picker::for_token(0x3bcb), Picker::for_token(0x3bcd));
    }
}
