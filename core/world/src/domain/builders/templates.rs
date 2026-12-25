//! The template list command replaces the country's full list. Re-read
//! both kinds at dispatch and reject any lossy serialization.
use super::*;
use eu4_harmony_core_native::containers;
const SYNCED: usize = 0x2300;
const LOCAL: usize = 0x22e8;
pub(in crate::domain) const ARMY_CLASS: usize = 0x1c4e6c8;
pub(in crate::domain) const NAVY_CLASS: usize = 0x1c4e620;
static CHECK: CheckedCall<5> = CheckedCall::direct(0x11c7a6a, "e8 e1 d3 ba ff", "Recruit template in a province");
pub(super) fn points() -> Vec<Point> {
    vec![
        CHECK.point(),
        Point::keep(0x14887cb, "ff 50 68", "Template is for armies").uses(&[0x68]),
        Point::keep(0x268228, "48 8d 0d f1 63 9e 01", "Fleet template class").uses(&[NAVY_CLASS]),
        Point::keep(0x268292, "48 8d 0d 2f 64 9e 01", "Army template class").uses(&[ARMY_CLASS]),
        Point::keep(0xd7423f, "c7 41 08 65 01 00 00", "Template base type").uses(&[8]),
        Point::keep(0xd74282, "44 89 41 30 44 88 49 34", "Template province count and option").uses(&[0x30, 0x34]),
        Point::keep(0xd75462, "48 8d 57 10", "Template name").uses(&[0x10]),
        Point::keep(0x268050usize, "48 81 c7 00 23 00 00", "Template command destination").uses(&[SYNCED]),
        Point::keep(0x267fa8usize, "48 8b 82 f0 22 00 00 48 2b 82 e8 22 00 00", "Local template bounds").uses(&[LOCAL, LOCAL + 8]),
        Point::keep(0x267f7busize, "c7 41 44 52 32 00 00", "Template list order"),
        Point::keep(0xa04ceeusize, "40 c7 40 44 9b 30 00 00", "Build template order"),
        Point::keep(0xd75453usize, "ba 1b 00 00 00", "Template name token"),
        Point::keep(0xd75483usize, "ba 86 30 00 00", "Template province count"),
        Point::keep(0xd75499usize, "ba a4 3b 00 00", "Template option"),
        Point::keep(0x26815ausize, "ba 48 32 00 00", "Army template list member"),
        Point::keep(0x268173usize, "ba 49 32 00 00", "Fleet template list member"),
        Point::keep(0x26ef93usize, "ba 88 30 00 00", "Army order member"),
        Point::keep(0x26efaeusize, "ba 89 30 00 00", "Fleet order member"),
        Point::keep(0x26ee92usize, "ba 43 28 00 00", "Template recruitment province"),
        Point::keep(0x268109usize, "ba 05 2a 00 00", "Template country"),
        Point::keep(0xd75f25usize, "44 8b 43 38 45 85 c0 74 0d ba 81 27 00 00", "Infantry count"),
        Point::keep(0xd75f3busize, "44 8b 43 3c 45 85 c0 74 0d ba 80 27 00 00", "Cavalry count"),
        Point::keep(0xd75f51usize, "44 8b 43 40 45 85 c0 74 0d ba 82 27 00 00", "Artillery count"),
        Point::keep(0xd76625usize, "44 8b 43 38 45 85 c0 74 0d ba 84 27 00 00", "Heavy ship count"),
        Point::keep(0xd7663busize, "44 8b 43 3c 45 85 c0 74 0d ba 85 27 00 00", "Light ship count"),
        Point::keep(0xd76651usize, "44 8b 43 44 45 85 c0 74 0d ba 86 27 00 00", "Transport count"),
        Point::keep(0xd76667usize, "44 8b 43 40 45 85 c0 74 0d ba 87 27 00 00", "Galley count"),
    ]
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Composition {
    pub fleet: bool,
    pub provinces: u16,
    pub counts: [u16; 4],
    pub(in crate::domain) option: bool,
}
impl Composition {
    pub fn new(fleet: bool) -> Self {
        Self { fleet, provinces: 1, counts: [0; 4], option: false }
    }
    pub fn valid(self) -> bool {
        self.provinces > 0 && (self.fleet || self.counts[3] == 0) && self.counts.iter().any(|&v| v != 0)
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template {
    pub name: GameText,
    pub plan: Composition,
}
impl Template {
    pub fn save(&self, actor: Tag) -> Option<Command> {
        if !self.plan.valid() || safe(&self.name).is_none() {
            return None;
        }
        Some(Command { actor, owner: actor, province: None, action: Action::Save(self.clone()) })
    }
}
fn safe(name: &GameText) -> Option<&str> {
    let s = std::str::from_utf8(name.as_bytes()).ok()?;
    (!s.trim().is_empty() && !s.contains(['"', '\\', '\r', '\n', '\0'])).then_some(s)
}
pub(in crate::domain) fn has_local_template(m: &Memory, country: Country, army: bool) -> GResult<bool> {
    let list = country.addr() + LOCAL;
    let start = m.ptr(list)?;
    for i in 0..containers::span(start, m.ptr(list + 8)?, 8, 512)? {
        let template = m.ptr(start + i * 8)?;
        if template != 0 && m.call(m.vslot(template, 0x68)?, &[template])? as u8 == u8::from(army) {
            return Ok(true);
        }
    }
    Ok(false)
}
fn read(m: &Memory, c: Country, offset: usize) -> GResult<Vec<Template>> {
    let list = c.addr() + offset;
    let start = m.ptr(list)?;
    let count = containers::span(start, m.ptr(list + 8)?, 8, 512)?;
    let mut items = Vec::new();
    for i in 0..count {
        let at = m.ptr(start + i * 8)?;
        let class = m.ptr(at)?;
        let fleet = class == m.at(NAVY_CLASS);
        if !fleet && class != m.at(ARMY_CLASS) {
            return Err("unknown unit template".to_string().into());
        }
        let field = |offset| -> GResult<u16> { u16::try_from(m.u32(at + offset)?).map_err(|e| e.to_string().into()) };
        let name = text(game_string::read(m, at + 0x10)?)?;
        let counts = [field(0x38)?, field(0x3c)?, field(0x40)?, if fleet { field(0x44)? } else { 0 }];
        let option = match m.u8(at + 0x34)? {
            0 => false,
            1 => true,
            _ => return Err("unknown template option".to_string().into()),
        };
        let plan = Composition { fleet, provinces: field(0x30)?, counts, option };
        items.push(Template { name, plan });
    }
    Ok(items)
}
pub(in crate::domain) fn local_templates(m: &Memory, c: Country) -> GResult<Vec<Template>> {
    read(m, c, LOCAL)
}
pub(super) fn all(m: &Memory, c: Country) -> GResult<Vec<Template>> {
    let synced = read(m, c, SYNCED)?;
    if synced.is_empty() {
        read(m, c, LOCAL)
    } else {
        Ok(synced)
    }
}
pub(super) fn page(m: &Memory, c: Country, fleet: bool) -> GResult<Snapshot> {
    Ok(Snapshot::Templates(all(m, c)?.into_iter().filter(|t| t.plan.fleet == fleet).collect()))
}
fn block(m: &Memory, plan: Composition, name: &str) -> Option<Block> {
    let key = |t| commands::type_name(m, t);
    let mut block = Block::new().quoted(&key(0x1b)?, name).word(&key(0x3086)?, plan.provinces);
    if plan.option {
        block = block.word(&key(0x3ba4)?, "yes")
    }
    let fields = if plan.fleet { [0x2784, 0x2785, 0x2787, 0x2786] } else { [0x2781, 0x2780, 0x2782, 0] };
    for (token, n) in fields.into_iter().zip(plan.counts) {
        if n > 0 {
            block = block.word(&key(token)?, n)
        }
    }
    Some(block)
}
// Allow the synchronized list to contain earlier additions still absent
// from the editor. An edit or deletion on either side needs reconciliation.
fn replacement(local: Vec<Template>, synced: Vec<Template>) -> Option<Vec<Template>> {
    if synced.is_empty() {
        Some(local)
    } else if synced.starts_with(&local) {
        Some(synced)
    } else {
        None
    }
}
pub(super) fn save(m: &Memory, c: Country, actor: Tag, new: &Template) -> Option<String> {
    let local = read(m, c, LOCAL).ok()?;
    let synced = read(m, c, SYNCED).ok()?;
    let mut items = replacement(local, synced)?;
    if !new.plan.valid() || items.len() >= 512 || items.iter().any(|t| t.name == new.name && t.plan.fleet == new.plan.fleet) {
        return None;
    }
    items.push(new.clone());
    let mut body = Block::new().tag(&commands::type_name(m, 0x2a05)?, actor.letters());
    for t in items {
        let token = if t.plan.fleet { 0x3249 } else { 0x3248 };
        body = body.block(&commands::type_name(m, token)?, block(m, t.plan, safe(&t.name)?)?)
    }
    Some(commands::write(&commands::type_name(m, 0x3252)?, body))
}
pub(super) fn train(m: &Memory, actor: Tag, p: ProvinceId, plan: Composition) -> Option<String> {
    let token = if plan.fleet { 0x3089 } else { 0x3088 };
    let body = Block::new()
        .tag(&commands::type_name(m, 0x2a05)?, actor.letters())
        .word(&commands::type_name(m, 0x2843)?, p.get())
        .block(&commands::type_name(m, token)?, block(m, plan, "")?);
    Some(commands::write(&commands::type_name(m, 0x309b)?, body))
}
#[repr(C)]
struct NativePlan {
    methods: usize,
    kind: usize,
    name: [usize; 4],
    provinces: u32,
    option: u32,
    counts: [u32; 4],
}
const _: () = assert!(size_of::<NativePlan>() == 0x48);
pub(super) fn allowed(m: &Memory, plan: Composition, actor: Tag, p: Province, out: usize) -> GResult<bool> {
    if !plan.valid() {
        return Ok(false);
    }
    let methods = m.at(if plan.fleet { NAVY_CLASS } else { ARMY_CLASS });
    let mut native = NativePlan {
        methods,
        kind: 0x165,
        name: game_string::empty(),
        provinces: u32::from(plan.provinces),
        option: u32::from(plan.option),
        counts: plan.counts.map(u32::from),
    };
    Ok(CHECK.target().call(m, [std::ptr::from_mut(&mut native) as usize, actor.0 as usize, p.addr(), 0, out])? as u8 != 0)
}

#[cfg(test)]
#[test]
fn templates_preserve_both_kinds_and_reject_conflicting_edits() {
    let mut army = Template { name: text("First").unwrap(), plan: Composition::new(false) };
    assert!(army.save(Tag(1)).is_none());
    army.plan.counts[0] = 5;
    let fleet = Template { name: text("Second").unwrap(), plan: Composition::new(true) };
    let synced = vec![army.clone(), fleet.clone()];
    assert_eq!(replacement(vec![army.clone()], synced.clone()), Some(synced.clone()));
    assert_eq!(replacement(vec![fleet], synced), None);
    let command = army.save(Tag(1)).unwrap();
    assert_eq!(command.bytes(), 5);
    assert_eq!(Snapshot::Templates(Box::new([army])).variable_bytes(), size_of::<Template>() + 5);
}
