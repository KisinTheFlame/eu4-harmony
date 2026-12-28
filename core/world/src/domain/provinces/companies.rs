//! The node button uses membership to choose its frame, then eligibility
//! to decide which provinces the player can actually assign.
use super::*;
use crate::{
    commands::movement::{HUNT_SETTING as DHARMA, SETTING},
    domain::CheckedCall,
    economy::{
        localized,
        Value::{Fixed, Text},
    },
    modifiers, ProvinceArray,
};
use eu4_harmony_core_native::{
    containers,
    objects::{campaign::functions::STATIC_MODIFIERS, gui::functions::ADD_MONTHS, RouteOptions},
};

static AVAILABLE: CheckedCall<0> = CheckedCall::direct(0x13ceef1, "e8 6a 5e 5a ff", "Trade companies available");
static INVESTMENTS: CheckedCall<3> = CheckedCall::direct(0x13d237e, "e8 bd f4 76 ff", "Investments lost when closing a trade company");
static BONUS: CheckedCall<3> = CheckedCall::direct(0x13cf933, "e8 08 0a 79 ff", "Production from trade companies in a node");
pub(super) static DATE: CheckedCall<3> = CheckedCall::direct(0x13cea4b, "e8 e0 6d 31 ff", "Trade company penalty end date");
const COMPANIES: usize = 0x58;
const OWNER: usize = 0x1c0;
const REGION: usize = 0x10;
const DEFINITION: usize = 8;
const NAME: usize = 0x70;
const PROVINCES: usize = 0x68;
pub(super) const PROVINCE_REGION: usize = 0x8a8;
const VALID: usize = 8;
const PRODUCTION: usize = 0x920;
const GOODS: i32 = 0x15;
pub(super) const MONTHS: usize = 0x233f244;
pub(super) const JOIN: [usize; 3] = [0xb00, 0x540, 0x530];
const LEAVE: [usize; 3] = [0xcc0, 0x520, 0x510];
const DESCRIBE: usize = 0x50;
const ADD_COMMAND: usize = 0x1c8dea0;
const REMOVE_COMMAND: usize = 0x1c8df48;

pub(super) fn points() -> Vec<Point> {
    vec![
        AVAILABLE.point(),
        INVESTMENTS.point(),
        BONUS.point(),
        DATE.point(),
        Point::keep(0x13cf10d, "4c 8b 7b 58 48 8b 7b 60", "Trade companies in node order").uses(&[COMPANIES, COMPANIES + 8]),
        Point::keep(0x13cf121, "49 8b 9d c0 01 00 00", "Trade company owner").uses(&[OWNER]),
        Point::keep(0x13cf173, "4d 8b 4d 10", "Region for the trade company shield").uses(&[REGION]),
        Point::keep(0x13ce552, "49 8b 4b 08 48 83 c1 70", "Name of the trade company region").uses(&[DEFINITION, NAME]),
        Point::keep(0x13d7061, "49 8b 44 24 70 49 2b 44 24 68", "Provinces in trade node definition order").uses(&[PROVINCES + 8, PROVINCES]),
        Point::keep(0x13d70c9, "48 8b 82 68 04 00 00", "Owner of a company candidate").uses(&[Province::OWNER]),
        Point::keep(0x13d70e1, "48 8b 8a a8 08 00 00 48 8b 01 ff 50 08", "Valid company region of a node province").uses(&[PROVINCE_REGION, VALID]),
        Point::keep(0x13d70ff, "f6 87 58 09 00 00 04", "Membership in a node company").uses(&[Province::HIDDEN, Province::TRADE_COMPANY_BIT as usize]),
        Point::keep(0x13d72d0, "8b 41 20", "Province number for bulk assignment").uses(&[Province::ID]),
        Point::keep(0x13cf940, "41 b8 15 00 00 00", "Goods produced modifier index").uses(&[GOODS as usize]),
        Point::keep(0x13cf94d, "48 8b 88 20 09 00 00", "Trade company production bonus").uses(&[PRODUCTION]),
        Point::keep(0x13ce922, "8b 15 1c 09 f7 00", "Months of penalty after leaving a trade company").uses(&[MONTHS]),
        Point::keep(0x13ce5fc, "48 8b 88 00 0b 00 00", "Trade company assignment effect").uses(&[JOIN[0]]),
        Point::keep(0x13ce66a, "48 8b 88 40 05 00 00", "Second trade company assignment effect").uses(&[JOIN[1]]),
        Point::keep(0x13ce6d8, "48 8b 88 30 05 00 00", "Third trade company assignment effect").uses(&[JOIN[2]]),
        Point::keep(0x13ce937, "48 8b 88 c0 0c 00 00", "Trade company removal penalty").uses(&[LEAVE[0]]),
        Point::keep(0x13ce97f, "48 8b 88 20 05 00 00", "Second trade company removal effect").uses(&[LEAVE[1]]),
        Point::keep(0x13ce9ed, "48 8b 88 10 05 00 00", "Third trade company removal effect").uses(&[LEAVE[2]]),
        Point::keep(0x13ce95f, "ff 50 50", "Describe trade company effects").uses(&[DESCRIBE]),
        Point::keep(0x13cecf2, "c7 43 44 a9 2f 00 00 48 c7 43 48 ff ff 00 00 48 8d 15 98 f1 8b 00 48 89 13", "Assign provinces to a company")
            .uses(&[0x2fa9, ADD_COMMAND]),
        Point::keep(0x13ced89, "c7 43 44 aa 2f 00 00 48 c7 43 48 ff ff 00 00 48 8d 15 a9 f1 8b 00 48 89 13", "Remove provinces from a company")
            .uses(&[0x2faa, REMOVE_COMMAND]),
        Point::method(ADD_COMMAND, 0x10, 0x5dac50, "Trade company assignment writer"),
        Point::method(REMOVE_COMMAND, 0x10, 0x5dac50, "Trade company removal writer"),
        Point::method(ADD_COMMAND, 0x20, 0x5dace0, "Trade company assignment reader"),
        Point::method(REMOVE_COMMAND, 0x20, 0x5dace0, "Trade company removal reader"),
        Point::keep(0x5dac6a, "ba 9d 28 00 00", "Trade company command country").uses(&[0x289d]),
        Point::keep(0x5dacc3, "ba c1 2f 00 00 48 8b cf e8 90 f4 e3 ff", "Trade company command province list").uses(&[0x2fc1, 0x41a160]),
    ]
}

#[derive(Default)]
struct Selection {
    join: bool,
    targets: Vec<ProvinceId>,
}

impl Selection {
    fn include(&mut self, id: ProvinceId, member: bool, eligible: bool) {
        // Even an ineligible nonmember switches the whole button to Add.
        if !member && !self.join {
            self.join = true;
            self.targets.clear();
        }
        if (member && !self.join) || (!member && eligible) {
            self.targets.push(id);
        }
    }

    fn written(&self, actor: Tag) -> Option<String> {
        self.targets.first()?;
        let list = self.targets.iter().fold(Block::new(), |list, id| list.value(id.get()));
        let verb = if self.join { "add_to_trade_company" } else { "remove_from_trade_company" };
        Some(write(verb, Block::new().tag("country", actor.letters()).block("province_list", list)))
    }
}

pub(super) fn region_name(m: &Memory, region: usize) -> GResult<Vec<u8>> {
    Ok(game_string::read(m, m.ptr(region + DEFINITION)? + NAME)?)
}

fn participants(m: &Memory, node: usize, page: &mut Page) -> GResult<()> {
    for company in containers::pointers(m, node + COMPANIES, crate::MAX_COUNTRY_TAG_SLOTS)? {
        let owner = Tag(m.u64(company + OWNER)?);
        let region = m.ptr(company + REGION)?;
        let tip = if region == 0 {
            Tip::default()
        } else {
            let who = details::country_name(m, owner)?;
            localized(m, c"WHO_HAS_TRADE_COMPANY_IN", [(c"WHO", Text(&who)), (c"REGION", Text(&region_name(m, region)?))])?.into()
        };
        page.node_companies.push(NodeCompany { owner, tip });
    }
    let mut power = 0i32;
    let (_, why) = game_string::written(m, |out| BONUS.target().call(m, [node, &raw mut power as usize, out]))?;
    let factor = modifiers::value(m, m.ptr(STATIC_MODIFIERS.call(m, [])? + PRODUCTION)?, GOODS)?;
    let amount = (i64::from(power) * i64::from(factor) / 1000) as i32;
    if amount == 0 {
        page.put(Field::CompanyProduction, b"0%")?;
    } else {
        page.put(Field::CompanyProduction, format!("+{:.1}%", amount as f32 / 1000.0 * 100.0))?;
    }
    let tip = localized(m, c"GOODS_PRODUCED_BONUS", [(c"VAL", Fixed(amount)), (c"WHY", Text(&why))])?;
    page.explain(Field::CompanyProduction, tip.as_bytes())
}

pub(super) fn effects(m: &Memory, join: bool) -> GResult<Vec<u8>> {
    let db = STATIC_MODIFIERS.call(m, [])?;
    let mut lines = Vec::new();
    for offset in if join { JOIN } else { LEAVE } {
        if !lines.is_empty() {
            lines.push(b'\n');
        }
        let set = m.ptr(db + offset)?;
        let describe = m.vslot(set, DESCRIBE)?;
        let title = usize::from(offset == LEAVE[0]);
        lines.extend(game_string::written(m, |out| m.call(describe, &[set, out, 0, 0, title, RouteOptions::NO_TAG as usize, 0]))?.1);
    }
    Ok(lines)
}

fn confirmation(m: &Memory, ctx: &Ctx, node: &[u8], region: usize, join: bool, losses: &[u8]) -> GResult<GameText> {
    let actor = ctx.player.0 as usize;
    let name = region_name(m, region)?;
    let changes = effects(m, join)?;
    if join {
        let mut body = if controls::MEMBER.target().call(m, [region, actor])? as u8 != 0 {
            let company = game_string::read(m, controls::COMPANY.target().call(m, [region, actor])?)?;
            localized(m, c"CONFIRM_ALL_JOIN_TRADE_COMPANY_DESC", [(c"NODE", Text(node)), (c"COMPANY", Text(&company))])?
        } else {
            localized(m, c"CONFIRM_ALL_JOIN_TRADE_COMPANY_DESC_NEW", [(c"NODE", Text(node)), (c"REGION", Text(&name))])?
        }
        .into_bytes();
        body.extend(b"\n\n");
        body.extend(changes);
        return text(body);
    }
    let mut body = localized(m, c"CONFIRM_ALL_LEAVE_TRADE_COMPANY_DESC", [(c"NODE", Text(node)), (c"COMPANY", Text(&name))])?.into_bytes();
    let mut end = ctx.date;
    ADD_MONTHS.call(m, [&raw mut end as usize, m.i32(m.at(MONTHS))? as usize])?;
    let (_, date) = game_string::written(m, |out| DATE.target().call(m, [&raw const end as usize, out, 0]))?;
    body.push(b'\n');
    body.extend(localized(m, c"TRADE_COMPANY_PENALTY", [(c"DATE", Text(&date)), (c"EFFECT", Text(&changes))])?.as_bytes());
    if SETTING.call(m, [m.at(DHARMA)])? as u8 != 0 {
        body.extend(losses);
    }
    text(body)
}

fn select(m: &Memory, ctx: &Ctx, array: ProvinceArray, node: &merchants::Node, page: &mut Page, available: bool) -> GResult<Selection> {
    let mut selection = Selection::default();
    let mut label = false;
    for ptr in containers::pointers(m, node.definition + PROVINCES, crate::MAX_PROVINCES)? {
        let Some(p) = Province::from_addr(ptr) else { continue };
        let region = m.ptr(ptr + PROVINCE_REGION)?;
        if region == 0 || m.call(m.vslot(region, VALID)?, &[region])? as u8 == 0 {
            continue;
        }
        if !label {
            page.put(Field::CompanyRegion, region_name(m, region)?)?;
            label = true;
            if !available {
                break;
            }
        }
        if p.owner(m)?.index() != ctx.player.index() {
            continue;
        }
        let Some(id) = ProvinceId::new(p.id(m)? as u32) else { continue };
        if array.get(id.get() as usize) != Some(p) {
            return Err("trade node province identity mismatch".to_string().into());
        }
        let member = p.hidden(m)? & Province::TRADE_COMPANY_BIT != 0;
        // This is the province view's DLC check and the same nine conditions
        // inlined by the node click path. A null reason omits the tooltip.
        let eligible = !member && details::ADD.target().call(m, [ctx.country.addr(), ptr, 0])? as u8 != 0;
        selection.include(id, member, eligible);
    }
    Ok(selection)
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, array: ProvinceArray, node: &merchants::Node, page: &mut Page) -> GResult<()> {
    let available = AVAILABLE.target().call(m, [])? as u8 != 0;
    let selection = select(m, ctx, array, node, page, available)?;
    if !available {
        return Ok(());
    }
    participants(m, node.address, page)?;
    let (action, key) = if selection.join {
        (Action::JoinCompany, c"CONFIRM_ALL_JOIN_TRADE_COMPANY_TITLE")
    } else {
        (Action::LeaveCompany, c"CONFIRM_ALL_LEAVE_TRADE_COMPANY_TITLE")
    };
    let Some(&first) = selection.targets.first() else {
        if selection.join {
            page.choice_pair(action, localized(m, key, [])?, localized(m, c"NO_ELIGABLE_TRADE_COMPANY_PROVINCES", [])?, None)?;
        }
        return Ok(());
    };
    let p = array.get(first.get() as usize).ok_or_else(|| "missing trade company province".to_string())?;
    let region = m.ptr(p.addr() + PROVINCE_REGION)?;
    let title = localized(m, key, [])?;
    let delayed = if selection.join {
        game_string::localized(m, c"ADD_ALL_PROVINCE_TO_COMPANY_DESC".as_ptr() as usize)?
    } else {
        game_string::written(m, |out| INVESTMENTS.target().call(m, [ctx.player.0 as usize, region, out]))?.1
    };
    let body = confirmation(m, ctx, details::province_name(page), region, selection.join, &delayed)?;
    let prompt = ConfirmPrompt::new(title.clone(), body);
    page.offer(action, Tip::new(title, text(delayed)?), selection.written(ctx.player), Some(prompt))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Country, CountryTable, NativeWorld};
    use eu4_harmony_core_native::test_image::{Image, Object};

    const ACTOR: Tag = Tag(0x0100_0001_0052_4f50);

    fn id(n: u32) -> ProvinceId {
        ProvinceId::new(n).unwrap()
    }

    #[test]
    fn ineligible_nonmembers_block_removal_in_either_order() {
        for first_member in [true, false] {
            let mut selection = Selection::default();
            selection.include(id(1), first_member, false);
            selection.include(id(2), !first_member, false);
            assert!(selection.join);
            assert_eq!(selection.written(ACTOR), None);
        }
    }

    #[test]
    fn valid_owned_provinces_are_ordered_by_node_and_rechecked_for_assignment() {
        extern "C" fn valid(_: usize) -> usize {
            1
        }
        extern "C" fn invalid(_: usize) -> usize {
            0
        }
        extern "C" fn allowed(_: usize, province: usize, reasons: usize) -> usize {
            usize::from(reasons == 0 && (Memory { base: 0 }).i32(province + Province::ID).unwrap() != 3)
        }
        let image = Image::new();
        image.function(details::ADD.target().rva(), allowed as *const ());
        let m = image.memory();
        let region = Object::new(16)
            .points_to(0, Object::new(16).u64(VALID, valid as *const () as u64))
            .points_to(DEFINITION, Object::new(NAME + 32).string(NAME, "Guinea"));
        let outside = Object::new(8).points_to(0, Object::new(16).u64(VALID, invalid as *const () as u64));
        let mut provinces = Object::new(7 * Province::SIZE);
        for n in 1..=6 {
            let offset = n * Province::SIZE;
            let owner = if n == 2 { Tag::NONE } else { ACTOR };
            let location = if n == 4 { outside.at() } else { region.at() };
            provinces = provinces.i32(offset + Province::ID, n as i32).u64(offset + Province::OWNER, owner.0).u64(offset + PROVINCE_REGION, location as u64);
        }
        provinces.set(Province::SIZE + Province::HIDDEN, &[Province::TRADE_COMPANY_BIT]);
        let array = ProvinceArray { first: provinces.at(), count: 7 };
        let order = [4, 1, 2, 6, 3, 5].map(|i| array.get(i).unwrap().addr() as u64);
        let definition = Object::new(PROVINCES + 16).vector(PROVINCES, &order);
        let node = merchants::Node { definition: definition.at(), address: 1, key: String::new() };
        let ctx = Ctx {
            player: ACTOR,
            date: 0,
            country: Country::from_addr(1).unwrap(),
            world: NativeWorld::from_addr(1).unwrap(),
            countries: CountryTable::from_addr(1).unwrap(),
        };
        let query = Query::selected(View::Trade, node.address).unwrap();
        let mut page = Page::new(query, ACTOR, id(1), ACTOR, ACTOR);
        let unavailable = select(m, &ctx, array, &node, &mut page, false).unwrap();
        assert_eq!(unavailable.written(ACTOR), None);
        assert_eq!(page.values, [(Field::CompanyRegion, text("Guinea").unwrap())]);
        let add = select(m, &ctx, array, &node, &mut page, true).unwrap();
        assert_eq!(add.written(ACTOR).unwrap(), r#"add_to_trade_company={ country="POR" province_list={ 6 5 } }"#);
        for i in [3, 5, 6] {
            provinces.set(i * Province::SIZE + Province::HIDDEN, &[Province::TRADE_COMPANY_BIT]);
        }
        let remove = select(m, &ctx, array, &node, &mut page, true).unwrap();
        assert_eq!(remove.written(ACTOR).unwrap(), r#"remove_from_trade_company={ country="POR" province_list={ 1 6 3 5 } }"#);
    }

    #[test]
    fn company_orders_require_confirmation_and_the_exact_province_list() {
        let mut page = Page::new(Query::selected(View::Trade, 1).unwrap(), ACTOR, id(1), ACTOR, ACTOR);
        for action in [Action::JoinCompany, Action::LeaveCompany] {
            let mut batch = Selection { join: action == Action::JoinCompany, targets: vec![id(1), id(2)] };
            assert!(page.choice(action, [], batch.written(ACTOR)).is_err());
            let prompt = ConfirmPrompt::new(text("title").unwrap(), text("body").unwrap());
            page.offer(action, Tip::default(), batch.written(ACTOR), Some(prompt.clone())).unwrap();
            let original = page.choices.last().unwrap().command.clone().unwrap();
            batch.targets.pop();
            page.offer(action, Tip::default(), batch.written(ACTOR), Some(prompt)).unwrap();
            assert_ne!(page.choices.last().unwrap().command.as_ref(), Some(&original));
        }
    }
}
