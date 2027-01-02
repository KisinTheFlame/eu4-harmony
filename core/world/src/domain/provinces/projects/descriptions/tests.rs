use super::*;
use crate::{Country, CountryTable, NativeWorld};
use eu4_harmony_core_native::test_image::{Image, Object};
use std::ffi::CStr;

const FRA: Tag = Tag(0x0100_0001_0041_5246);

fn page() -> Page {
    let mut query = Query::selected(View::Province, 27).unwrap();
    query.detail = Detail::Buildings;
    Page::new(query, FRA, ProvinceId::new(45).unwrap(), FRA, FRA)
}

extern "C" fn no(_: usize) -> usize {
    0
}

fn image() -> Image {
    extern "C" fn lookup(out: usize, key: *const std::ffi::c_char, values: usize, count: usize) -> usize {
        let value = |i| unsafe { game_string::text((values + i * game_string::VALUE + game_string::VALUE_TEXT) as *const u8) };
        let result: &[u8] = match (unsafe { CStr::from_ptr(key) }.to_bytes(), count) {
            (b"CONFIRMGREATPROJECTTITLE", 1) => value(0usize),
            (b"CONFIRMGREATPROJECTBUILDDESC", 2) => value(0),
            (b"CONFIRMGREATPROJECTTEXTLEDGER", 2) => value(1),
            (b"CANAL_TYPE_NAME", 0) => b"canal",
            (b"CANCEL_GREAT_PROJECT", 1) => value(0),
            (b"CANCEL_GREAT_PROJECT_PROGRESS", 3) => value(0),
            (b"CONFIRMGREATPROJECT_BOOST_TITLE", 0) => b"B",
            (b"CONFIRMGREATPROJECT_BOOST_MONEY_TEXT", 2) => value(0),
            (b"CONFIRMGREATPROJECT_BOOST_MANPOWER_TEXT", 2) => value(1),
            (b"CANNOT_BOOST_PROGRESS_NO_CONSTRUCTION", 0) => b"none",
            _ => b"",
        };
        unsafe { game_string::set_inline(out as *mut u8, result) };
        out
    }
    let image = Image::new();
    image
        .function(game_string::LOCALIZE_AT.rva(), lookup as *const ())
        .function(game_string::VALUE_NEW.rva(), no as *const ())
        .function(game_string::VALUE_DESTROY.rva(), no as *const ())
        .function(game_string::DESTROY_AT.rva(), no as *const ());
    image
}

fn context(object: &Object) -> Ctx {
    Ctx {
        country: Country::from_addr(object.at()).unwrap(),
        countries: CountryTable::from_addr(object.at()).unwrap(),
        world: NativeWorld::from_addr(object.at()).unwrap(),
        date: 10,
        player: FRA,
    }
}

#[test]
fn an_unbuilt_canal_appears_without_a_home_and_only_becomes_clickable_when_affordable() {
    thread_local! {
        static DB: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        static ACTIVE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }
    extern "C" fn active(_: usize, kind: usize) -> usize {
        if kind == 8 {
            ACTIVE.get()
        } else {
            0
        }
    }
    extern "C" fn completion(_: usize, out: &mut i32) -> usize {
        *out = 501;
        std::ptr::from_mut(out) as usize
    }
    extern "C" fn database() -> usize {
        DB.get()
    }
    extern "C" fn lookup(manager: usize, _: usize) -> usize {
        manager
    }
    extern "C" fn build(_: usize, funds: &usize, _: usize, reasons: usize, ignore_price: usize) -> usize {
        usize::from(reasons == 0 && (ignore_price == 1 || *funds > 0))
    }
    extern "C" fn benefits(_: usize, out: usize, _: usize, _: usize, tier: usize) -> usize {
        if tier == 1 {
            unsafe { game_string::set_inline(out as *mut u8, b"benefit") };
        }
        out
    }
    let image = image();
    image
        .function(DATABASE.target().rva(), database as *const ())
        .function(LOOKUP.target().rva(), lookup as *const ())
        .function(CONSTRUCTION.target().rva(), active as *const ())
        .function(CANCEL_TIP.target().rva(), no as *const ())
        .function(PROGRESS_TIP.target().rva(), no as *const ())
        .i32(prompts::REFUND_THRESHOLD, 500)
        .function(BUILD.target().rva(), build as *const ())
        .function(BUILD_COST.target().rva(), no as *const ())
        .function(BENEFITS.target().rva(), benefits as *const ())
        .function(HISTORY.target().rva(), no as *const ())
        .function(EFFECTS.target().rva(), no as *const ())
        .function(BUILD_TIP.target().rva(), no as *const ());
    let def = Object::new(STRIDE)
        .string(GreatProjectDef::KEY, "kiel_canal")
        .string(prompts::PROJECT_NAME, "Kiel")
        .u8(START_TIER, 1)
        .u8(GreatProjectDef::KIND, GreatProjectDef::CANAL);
    let db = Object::new(COUNT + 4).u64(DEFINITIONS, def.at() as u64).i32(COUNT, 1);
    DB.set(db.at());
    let project = Object::new(GreatProject::SIZE)
        .u64(GreatProject::DEFINITION, def.at() as u64)
        .points_to(0, Object::new(EXISTS + 8).u64(EXISTS, no as *const () as u64));
    let world = Object::new(NativeWorld::GREAT_PROJECTS + 8).points_to(NativeWorld::GREAT_PROJECTS, project);
    let province = Object::new(Province::SIZE);
    for affordable in [false, true] {
        world.set(0, &usize::from(affordable).to_ne_bytes());
        let mut page = page();
        page.put(Field::Name, b"site").unwrap();
        capture(image.memory(), &context(&world), Province::from_addr(province.at()).unwrap(), &mut page).unwrap();
        assert_eq!(page.projects.len(), 1);
        let row = &page.projects[0];
        assert_eq!(row.sprite.as_bytes(), b"GFX_great_project_kiel_canal");
        assert_eq!(row.build, Some(Action::BuildProject(0)));
        assert!(!row.present && row.tier.is_none() && row.relocate.is_none() && row.money.is_none() && row.manpower.is_none() && row.progress.is_none());
        let choice = &page.choices[0];
        assert_eq!(choice.command.is_some(), affordable);
        assert_eq!(choice.confirm.is_some(), affordable);
        if affordable {
            let prompt = choice.confirm.as_ref().unwrap();
            assert_eq!(prompt.title.as_bytes(), b"Kiel");
            assert_eq!(prompt.body.as_bytes(), b"benefit\nsite");
            assert_eq!(
                choice.command.as_ref().unwrap().order,
                Order::Written(text(r#"constructgreatproject={ great_projects="kiel_canal" province=45 builder="FRA" }"#).unwrap())
            );
        }
    }
    let construction = Object::new(KIND + 8)
        .points_to(0, Object::new(construction::COMPLETION + 8).u64(construction::COMPLETION, completion as *const () as u64))
        .u64(Construction::MAKES, def.at() as u64)
        .u64(Construction::PROVINCE, province.at() as u64)
        .i32(Construction::START, 29)
        .i32(Construction::PROGRESS, 465);
    ACTIVE.set(construction.at());
    world.set(0, &0usize.to_ne_bytes());
    for own in [false, true] {
        let builder = if own { FRA.0 } else { 2u64 << 32 };
        construction.set(Construction::BUILDER, &builder.to_ne_bytes());
        let mut page = page();
        capture(image.memory(), &context(&world), Province::from_addr(province.at()).unwrap(), &mut page).unwrap();
        assert_eq!(page.projects.len(), 1);
        let row = &page.projects[0];
        assert!(row.money.is_none() && row.manpower.is_none());
        assert_eq!(row.progress.is_some(), own);
        if let Some(bar) = &row.progress {
            assert_eq!(bar.percent, 47);
            assert_eq!(bar.action, Action::CancelProject { index: 0, start: 29, kind: 0, refund: 500 });
            let prompt = page.choices.iter().find(|choice| choice.action == bar.action).unwrap().confirm.as_ref().unwrap();
            assert_eq!(prompt.title.as_bytes(), b"canal");
            assert_eq!(prompt.body.as_bytes(), b"Kiel");
        }
    }
    ACTIVE.set(0);
    DB.set(0);
}

#[test]
fn both_boost_buttons_offer_the_matching_shift_price_and_order_only_during_construction() {
    extern "C" fn can_pay(_: usize, _: usize) -> usize {
        1
    }
    let image = image();
    image
        .function(MONEY.target().rva(), can_pay as *const ())
        .function(MANPOWER.target().rva(), can_pay as *const ())
        .i32(Boost::MONEY_COST, 250500)
        .i32(Boost::MONEY_DAYS, 120000)
        .i32(Boost::MANPOWER_COST, 10000)
        .i32(Boost::MANPOWER_DAYS, 30100);
    let object = Object::new(Construction::START + 8).i32(Construction::START, 713);
    let ctx = context(&object);
    let site = Site {
        m: image.memory(),
        ctx: &ctx,
        province: Province::from_addr(object.at()).unwrap(),
        manager: GreatProjects::from_addr(object.at()).unwrap(),
        construction: None,
    };
    for (payment, ordinary, shifted, kind) in [(Boost::Money, "250", "1252", 1), (Boost::Manpower, "30", "150", 0)] {
        let mut page = page();
        site.boost(&mut page, 4, "abbey", None, payment).unwrap();
        assert_eq!(page.choices.len(), 1);
        assert!(page.choices[0].command.is_none() && page.choices[0].confirm.is_none());
        assert_eq!(page.choices[0].delayed.as_bytes(), b"none");
        site.boost(&mut page, 4, "abbey", Construction::from_addr(object.at()), payment).unwrap();
        assert_eq!(page.choices.len(), 3);
        for (shift, amount, index, code) in [(false, ordinary, 1, kind), (true, shifted, 2, kind + 2)] {
            let choice = &page.choices[index];
            assert_eq!(choice.action, Action::BoostProject { index: 4, start: Some(713), payment, shift });
            assert_eq!(choice.confirm.as_ref().unwrap().body.as_bytes(), amount.as_bytes());
            let expected = format!(r#"boost_great_project={{ great_projects="abbey" province=45 type={code} builder="FRA" }}"#);
            assert_eq!(choice.command.as_ref().unwrap().order, Order::Written(text(expected).unwrap()));
        }
    }
}

#[test]
fn cancellation_is_bound_to_the_construction_and_the_displayed_refund() {
    let mut page = page();
    let cancel = |start, refund| Action::CancelProject { index: 7, start, kind: 1, refund };
    for action in [cancel(28, 1000), cancel(29, 1000), cancel(28, 500)] {
        let written = order(action, "abbey", page.province, FRA);
        assert_eq!(written, r#"cancel_great_project={ country="FRA" province=45 great_projects="abbey" }"#);
        assert!(page.choice(action, [], Some(written.clone())).is_err());
        page.offer(action, Tip::default(), Some(written), Some(ConfirmPrompt::default())).unwrap();
    }
    assert_ne!(page.choices[0].command, page.choices[1].command);
    assert_ne!(page.choices[0].command, page.choices[2].command);
}
