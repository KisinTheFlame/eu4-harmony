//! State recruitment uses the selected province for the button check.
//! Banners and Cawa then recruit in the state's first suitable province.
use super::*;
use crate::{
    domain::{builders, internal::missionaries::PROGRESS_SEPARATOR},
    economy::{localized, Value::Text},
    modifiers,
};

static LIMIT: CheckedCall<3> = CheckedCall::direct(0x135022f, "e8 bc c1 0a ff", "Special regiment force limit");
static DESTINATION: CheckedCall<1> = CheckedCall::direct(0x133abc8, "e8 c3 42 78 ff", "First suitable state recruitment province");
static BANNER_COUNT: CheckedCall<2> = CheckedCall::direct(0x134fe9c, "e8 1f e1 76 ff", "State banner count and sources");
static CAWA_COUNT: CheckedCall<2> = CheckedCall::direct(0x135084a, "e8 c1 de 76 ff", "State Cawa count and sources");
static BANNER_EFFECT: CheckedCall<2> = CheckedCall::direct(0x134fdf0, "e8 4b aa fe ff", "Corruption from raising banners");
static CAWA_EFFECT: CheckedCall<2> = CheckedCall::direct(0x135079e, "e8 2d e0 76 ff", "Effects of conscripting Cawa");
static JANISSARIES: CheckedCall<2> = CheckedCall::direct(0x134e7f2, "e8 e9 32 77 ff", "State Janissary requirements");
static JANISSARY_EFFECT: CheckedCall<2> = CheckedCall::direct(0x134e80e, "e8 1d 37 77 ff", "Effects of conscripting Janissaries");
static JANISSARY_COUNT: CheckedCall<1> = CheckedCall::direct(0x133ba38, "e8 73 67 78 ff", "Janissaries conscripted in a state");
static REASON: CheckedCall<3> = CheckedCall::direct(0x134e86b, "e8 90 d3 16 00", "Format the missing state requirement");
const BANNERS: usize = 0x1c84;
const CAWA: usize = 0x1ca0;
const STATE_OWNER: usize = 0x1c;
const CAVALRY_SHARE: usize = 0x12b;
const JANISSARY: u8 = 5;

pub(super) fn points() -> Vec<Point> {
    vec![
        LIMIT.point(),
        DESTINATION.point(),
        BANNER_COUNT.point(),
        CAWA_COUNT.point(),
        BANNER_EFFECT.point(),
        CAWA_EFFECT.point(),
        JANISSARIES.point(),
        JANISSARY_EFFECT.point(),
        JANISSARY_COUNT.point(),
        REASON.point(),
        Point::keep(0x1350246, "8b ba 84 1c 00 00", "Current banner regiments").uses(&[BANNERS]),
        Point::keep(0x1350bf4, "8b ba a0 1c 00 00", "Current Cawa regiments").uses(&[CAWA]),
        Point::keep(0x134e97f, "49 8b 40 1c", "Janissary state owner").uses(&[STATE_OWNER]),
        Point::keep(0x133ac61, "81 38 2b 01 00 00", "Cavalry share of banners").uses(&[CAVALRY_SHARE]),
        Point::keep(0x133ad80, "c7 40 58 01 00 00 00 c7 40 5c 02 00 00 00", "Banner cavalry order").uses(&[Regiments::Banners as usize]),
        Point::keep(0x133ae33, "44 89 60 58 c7 40 5c 02 00 00 00", "Banner infantry order").uses(&[Regiments::Banners as usize]),
        Point::keep(0x133bdc8, "89 50 58 c7 40 5c 09 00 00 00", "Cawa infantry order").uses(&[Regiments::Cawa as usize]),
        Point::keep(0x133bac6, "89 50 58 c7 40 5c 05 00 00 00", "Janissary infantry order").uses(&[JANISSARY as usize]),
    ]
}

#[derive(Clone, Copy)]
#[repr(u8)]
pub(super) enum Regiments {
    Banners = 2,
    Cawa = 9,
}

pub(super) fn raise(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page, units: Regiments) -> GResult<()> {
    let (field, offset, count, source, action, kind) = match units {
        Regiments::Banners => (Field::BannerCount, BANNERS, &BANNER_COUNT, c"BANNERS_FROM_TT", Action::RaiseBanners, 1),
        Regiments::Cawa => (Field::CawaCount, CAWA, &CAWA_COUNT, c"CAWA_FROM_TT", Action::RaiseCawa, 0),
    };
    let country = ctx.country.addr();
    let current = m.i32(country + offset)?;
    let limit = LIMIT.target().call(m, [country, units as usize, 0])? as i32;
    let label = localized(m, c"BANNER_TXT", [(c"CURR", Text(current.to_string().as_bytes())), (c"ALLOW", Text(limit.to_string().as_bytes()))])?;
    page.put(field, label)?;
    let Some(state) = p.state(m)? else { return page.choice(action, [], None) };
    let state = state.addr();
    let (amount, sources) = game_string::written(m, |out| count.target().call(m, [state, out]))?;
    let amount = amount as i32;
    let name = localized(m, c"STATE_OF", [(c"NAME", Text(descriptions::area_name(page)))])?;
    let mut breakdown = localized(m, source, [(c"NAME", Text(name.as_bytes())), (c"AMOUNT", Text(amount.to_string().as_bytes()))])?.into_bytes();
    breakdown.extend(sources);
    page.explain(field, breakdown)?;

    let (allowed, reasons) = game_string::written(m, |out| builders::can_recruit_special(m, ctx.country, p, kind, units as u8, 1, out))?;
    if !allowed {
        return page.choice(action, reasons, None);
    }
    let (_, effect) = game_string::written(m, |out| match units {
        Regiments::Banners => BANNER_EFFECT.target().call(m, [out, state]),
        Regiments::Cawa => CAWA_EFFECT.target().call(m, [state, out]),
    })?;
    let Some(destination) = Province::from_addr(DESTINATION.target().call(m, [state])?) else { return page.choice(action, effect, None) };
    let Some(target) = ProvinceId::new(destination.id(m)? as u32) else { return page.choice(action, effect, None) };
    match units {
        Regiments::Banners => {
            let ratio = modifiers::value(m, modifiers::values(m, country)?, CAVALRY_SHARE as i32)?;
            let Some(order) = banners(target, amount, ratio) else { return page.choice(action, effect, None) };
            let prompt =
                ConfirmPrompt { title: localized(m, c"CONFIRRAISEBANNER", [])?, body: localized(m, c"CONFIRRAISEBANNER_TEXT", [(c"EFFECT", Text(&effect))])? };
            page.offer_order(action, text(effect)?.into(), Some(order), Some(prompt))
        }
        Regiments::Cawa => {
            let prompt = ConfirmPrompt { title: localized(m, c"CREATECAWA", [])?, body: text(effect)? };
            let written = builders::recruit_special(ctx.player, target, kind, units as u8, amount);
            page.offer(action, prompt.body.clone().into(), Some(written), Some(prompt))
        }
    }
}

// The confirm handler rounds positive fractional cavalry up and only
// posts positive groups, in cavalry then infantry order.
fn banners(target: ProvinceId, amount: i32, ratio: i32) -> Option<Order> {
    let scaled = (i64::from(amount.wrapping_mul(1000)) * i64::from(ratio) / 1000) as i32;
    let cavalry = scaled / 1000 + i32::from(scaled % 1000 > 0);
    let infantry = amount.wrapping_sub(cavalry);
    (cavalry > 0 || infantry > 0).then_some(Order::Banners { target, cavalry, infantry })
}

pub trait BuildCommand: Sized {
    fn banner_orders<'m>(&self, m: &'m Memory, world: &World, actor: Tag) -> Option<Vec<NativeCommand<'m>>>;
    fn banner_texts(&self, page: &Page) -> Option<impl Iterator<Item = String>>;
}
impl BuildCommand for Command {
    // Revalidate the whole split once before submitting either order.
    fn banner_orders<'m>(&self, m: &'m Memory, world: &World, actor: Tag) -> Option<Vec<NativeCommand<'m>>> {
        if self.action != Action::RaiseBanners || self.actor != actor || world.player.acting() != Some(actor) {
            return None;
        }
        let Snapshot::Page(page) = super::super::capture(m, world, &self.query, Some(self.province)).ok()? else { return None };
        let commands = self.banner_texts(&page)?.map(|written| NativeCommand::from_written(m, &written).ok()).collect();
        commands
    }
    fn banner_texts(&self, page: &Page) -> Option<impl Iterator<Item = String>> {
        let Order::Banners { target, cavalry, infantry } = self.order else { return None };
        if !page.choices.iter().any(|choice| choice.command.as_ref() == Some(self) && choice.confirm.is_some()) {
            return None;
        }
        let actor = self.actor;
        Some(
            [(1, cavalry), (0, infantry)]
                .into_iter()
                .filter(|&(_, amount)| amount > 0)
                .map(move |(kind, amount)| builders::recruit_special(actor, target, kind, Regiments::Banners as u8, amount)),
        )
    }
}

pub(super) fn janissaries(m: &Memory, p: Province, page: &mut Page) -> GResult<()> {
    let action = Action::CreateJanissaries;
    let mut main = localized(m, c"STATE_JANISSARIES_TITLE", [])?.into_bytes();
    main.extend(game_string::read(m, m.at(PROGRESS_SEPARATOR))?);
    main.extend(localized(m, c"STATE_JANISSARIES_DESC", [])?.into_bytes());
    let Some(state) = p.state(m)? else {
        let reason = localized(m, c"CANNOT_CREATE_JANISSARIES_NOT_STATE", [])?;
        let (_, line) = game_string::with_string(m, reason.as_bytes(), |msg| game_string::written(m, |out| REASON.target().call(m, [out, msg, 0])))?;
        return page.choice_pair(action, main, line, None);
    };
    let state = state.addr();
    let (allowed, reasons) = game_string::written(m, |out| JANISSARIES.target().call(m, [state, out]))?;
    if allowed as u8 == 0 {
        return page.choice_pair(action, main, reasons, None);
    }
    let (_, effect) = game_string::written(m, |out| JANISSARY_EFFECT.target().call(m, [state, out]))?;
    if Tag(m.u64(state + STATE_OWNER)?).index() != page.actor.index() {
        return page.choice_pair(action, main, effect, None);
    }
    let amount = JANISSARY_COUNT.target().call(m, [state])? as i32;
    let prompt = ConfirmPrompt { title: localized(m, c"CREATEJANISSARIES", [])?, body: localized(m, c"CREATEJANISSARIES_TEXT", [(c"EFFECT", Text(&effect))])? };
    // Unlike the other two confirmations the native order names the selected province.
    let written = builders::recruit_special(page.actor, page.province, 0, JANISSARY, amount);
    page.offer(action, Tip::new(text(main)?, text(effect)?), Some(written), Some(prompt))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> Page {
        let actor = Tag(u32::from_le_bytes(*b"FRA\0") as u64);
        let mut query = Query::selected(View::Province, 171).unwrap();
        query.detail = Detail::State;
        Page::new(query, actor, ProvinceId::new(171).unwrap(), actor, actor)
    }

    #[test]
    fn the_confirmed_split_is_bound_to_the_destination_and_posts_cavalry_first() {
        let mut page = page();
        let target = ProvinceId::new(183).unwrap();
        let action = Action::RaiseBanners;
        let order = banners(target, 5, 500);
        assert!(page.offer_order(action, Tip::default(), order.clone(), None).is_err());
        page.offer_order(action, Tip::default(), order, Some(ConfirmPrompt::default())).unwrap();
        let command = page.choices[0].command.clone().unwrap();
        assert_eq!(
            command.banner_texts(&page).unwrap().collect::<Vec<_>>(),
            [
                r#"hire_special_regiment={ members={ dummy="FRA" dummy=2 dummy=1 dummy=183 dummy=3 } }"#,
                r#"hire_special_regiment={ members={ dummy="FRA" dummy=2 dummy=0 dummy=183 dummy=2 } }"#,
            ]
        );
        for order in [banners(page.province, 5, 500), banners(target, 4, 500), banners(target, 5, 750)] {
            page.choices[0].command.as_mut().unwrap().order = order.unwrap();
            assert!(command.banner_texts(&page).is_none());
        }
    }

    #[test]
    fn a_single_banner_group_never_sends_a_zero_count_order() {
        let mut page = page();
        let target = page.province;
        assert_eq!(banners(target, 0, 500), None);
        for (ratio, kind) in [(0, 0), (1, 1), (1000, 1)] {
            page.offer_order(Action::RaiseBanners, Tip::default(), banners(target, 1, ratio), Some(ConfirmPrompt::default())).unwrap();
            let command = page.choices.last().unwrap().command.as_ref().unwrap();
            assert_eq!(command.banner_texts(&page).unwrap().collect::<Vec<_>>(), [builders::recruit_special(page.actor, target, kind, 2, 1)]);
        }
    }

    #[test]
    fn cawa_and_janissaries_keep_disabled_reasons_and_require_confirmation() {
        let mut page = page();
        for (action, category) in [(Action::RaiseCawa, 9), (Action::CreateJanissaries, JANISSARY)] {
            let written = builders::recruit_special(page.actor, page.province, 0, category, 4);
            assert!(page.choice(action, [], Some(written.clone())).is_err());
            page.choice_pair(action, b"A", b"B", None).unwrap();
            let disabled = page.choices.last().unwrap();
            assert_eq!(disabled.delayed.as_bytes(), b"B");
            assert!(disabled.command.is_none() && disabled.confirm.is_none());
            let prompt = ConfirmPrompt { title: text(b"T").unwrap(), body: text(b"E").unwrap() };
            page.offer(action, Tip::default(), Some(written.clone()), Some(prompt.clone())).unwrap();
            let enabled = page.choices.last().unwrap();
            assert_eq!(enabled.confirm.as_ref(), Some(&prompt));
            assert_eq!(enabled.command.as_ref().unwrap().order, Order::Written(text(written).unwrap()));
        }
    }

    #[test]
    fn only_the_state_owner_can_confirm_janissaries_in_the_selected_province() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        extern "C" fn unused(_: usize) -> usize {
            0
        }
        extern "C" fn initialize(arg: usize) -> usize {
            unsafe { *((arg + game_string::VALUE_TEXT + game_string::CAPACITY) as *mut usize) = game_string::INLINE };
            arg
        }
        extern "C" fn localize(out: usize, key: *const std::ffi::c_char, values: usize, count: usize) -> usize {
            let bytes = match unsafe { std::ffi::CStr::from_ptr(key) }.to_bytes() {
                b"STATE_JANISSARIES_TITLE" => b"T".as_slice(),
                b"STATE_JANISSARIES_DESC" => b"D",
                b"CREATEJANISSARIES" => b"C",
                b"CREATEJANISSARIES_TEXT" if count == 1 => unsafe { game_string::text((values + game_string::VALUE_TEXT) as *const u8) },
                _ => b"?",
            };
            unsafe { game_string::set_inline(out as *mut u8, bytes) };
            out
        }
        extern "C" fn allowed(_: usize, _: usize) -> usize {
            1
        }
        extern "C" fn count(_: usize) -> usize {
            3
        }
        extern "C" fn effect(_: usize, out: usize) -> usize {
            unsafe { game_string::set_inline(out as *mut u8, b"E") };
            out
        }
        let image = Image::new();
        image
            .function(game_string::LOCALIZE_AT.rva(), localize as *const ())
            .function(game_string::VALUE_NEW.rva(), initialize as *const ())
            .function(game_string::VALUE_DESTROY.rva(), unused as *const ())
            .function(game_string::DESTROY_AT.rva(), unused as *const ())
            .function(JANISSARIES.target().rva(), allowed as *const ())
            .function(JANISSARY_EFFECT.target().rva(), effect as *const ())
            .function(JANISSARY_COUNT.target().rva(), count as *const ())
            .u64(PROGRESS_SEPARATOR, u64::from(b'|'))
            .u64(PROGRESS_SEPARATOR + game_string::SIZE, 1)
            .u64(PROGRESS_SEPARATOR + game_string::CAPACITY, game_string::INLINE as u64);
        for own in [true, false] {
            let mut page = page();
            let state = Object::new(STATE_OWNER + 8).u64(STATE_OWNER, if own { page.actor.0 } else { 1 << 32 });
            let province = Object::new(Province::SIZE).points_to(Province::STATE, state);
            janissaries(image.memory(), Province::from_addr(province.at()).unwrap(), &mut page).unwrap();
            let choice = &page.choices[0];
            assert_eq!(choice.tip.as_bytes(), b"T|D");
            assert_eq!(choice.delayed.as_bytes(), b"E");
            assert_eq!(choice.confirm.is_some(), own);
            assert_eq!(choice.command.is_some(), own);
            if own {
                assert_eq!(choice.confirm.as_ref().unwrap().body.as_bytes(), b"E");
                assert_eq!(
                    choice.command.as_ref().unwrap().order,
                    Order::Written(text(r#"hire_special_regiment={ members={ dummy="FRA" dummy=5 dummy=0 dummy=171 dummy=3 } }"#).unwrap())
                );
            }
        }
    }
}
