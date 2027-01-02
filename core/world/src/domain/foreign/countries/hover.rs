//! Only names handled before the native dispatch to live child lists are
//! eligible here. An unknown name would enter a real window lookup.
use super::{
    formatting::{native_trimmed, Tip, Values},
    header, Country, Ctx, GResult, Memory, Tab, Tag,
};
use crate::domain::internal::tooltip::trim;
use eu4_harmony_core_native::{game_string, objects::gui::diplomacy_page, points::GameFunction};
use std::ffi::CStr;

type Tips = Box<[(&'static CStr, Tip)]>;
const CONTROLS: &[&CStr] = &[
    c"member_of_HRE",
    c"ruler_adm_value",
    c"ruler_dip_value",
    c"ruler_mil_value",
    c"land_forcelimit_value",
    c"naval_forcelimit_value",
    c"manpower_value",
    c"religion_icon",
    c"personality_icons_strip",
    c"sort_name",
    c"sort_opinion",
    c"label_fog",
    c"label_ruler",
    c"spy_icon",
    c"spy_value",
    c"cultures_value",
    c"cultures_icon",
    c"government_rank",
    c"techgroup_icon",
    c"improve_relation_icon",
    c"improve_relation_value",
    c"corruption_value",
    c"corruption_icon",
    c"label_nation",
    c"countryshield",
    c"prestige_icon",
    c"prestige_value",
    c"label_rivals_not_possible",
    c"stability_icon",
    c"stability_value",
    c"revanchism_icon",
    c"revanchism_value",
    c"score_icon",
    c"score_value",
    c"policies_icon",
    c"policies_value",
    c"ideas_icon",
    c"ideas_value",
    c"adm_icon",
    c"adm_value",
    c"dip_icon",
    c"dip_value",
    c"mil_icon",
    c"mil_value",
    c"show_opinions",
    c"show_diploactions",
    c"show_diplofeedback",
    c"sort_opinion_1",
    c"sort_opinion_2",
    c"sort_opinion_3",
    c"sort_opinion_4",
    c"sort_opinion_5",
];

pub(super) fn read(m: &Memory, ctx: &Ctx, c: Country, target: Tag, h: &mut header::Header, tab: Tab) -> GResult<Tips> {
    let mut root = [0usize; 32];
    let mut owner = Values::<320>::new(m);
    owner.put(diplomacy_page::ROOT, &(root.as_mut_ptr() as usize).to_le_bytes())?;
    // A tag includes its slot and validity in the high half.
    owner.put(diplomacy_page::TARGET, &target.0.to_le_bytes())?;
    owner.put(diplomacy_page::VIEWER, &ctx.player.0.to_le_bytes())?;
    let writer = GameFunction::at(diplomacy_page::HOVER);
    let mut tips = Vec::new();
    let mut add = |at: usize, names: &[&'static CStr]| -> GResult<()> {
        for &name in names {
            let tip = native_trimmed(m, writer, at, name)?;
            if !tip.main.is_empty() || !tip.delayed.is_empty() {
                tips.push((name, tip));
            }
        }
        Ok(())
    };
    add(owner.addr(), CONTROLS)?;
    if h.secondary.is_some() {
        add(owner.addr(), &[c"secondary_religion_icon"])?;
    }
    if h.school.is_some() {
        add(owner.addr(), &[c"religious_school_icon"])?;
    }
    if h.election.is_some() {
        add(owner.addr(), &[c"election_info"])?;
    }
    if h.heir.is_some() {
        add(owner.addr(), &[c"monarch_heir_name", c"monarch_heir_info"])?;
    }
    if target == ctx.player {
        add(owner.addr(), &[c"button_createvassals", c"reputation_value", c"reputation_icon", c"reputation_bg"])?;
        // The cached tooltip includes two strings, flags and trailing padding.
        let mut cached = Values::<324>::new(m);
        cached.put(diplomacy_page::ROOT, &(root.as_mut_ptr() as usize).to_le_bytes())?;
        cached.put(diplomacy_page::TARGET, &target.0.to_le_bytes())?;
        cached.put(diplomacy_page::VIEWER, &ctx.player.0.to_le_bytes())?;
        h.slots = header::supported_relations(m, c, &mut cached)?;
        add(cached.addr(), &[c"num_relations_icon", c"num_relations_value"])?;
    } else {
        add(owner.addr(), &[c"button_view_player_country", c"attitude_icons_strip", c"attitude_icons_strip02"])?;
        if tab == Tab::Feedback {
            add(
                owner.addr(),
                &[
                    c"trust_value",
                    c"trust_label",
                    c"favors_value",
                    c"favors_label",
                    c"join_offensive_wars_checkbox",
                    c"manual_manage_label",
                    c"manual_manage_checkbox",
                    c"friendly_label",
                    c"friendly_checkbox",
                    c"hostile_label",
                    c"hostile_checkbox",
                    c"neutral_label",
                    c"neutral_checkbox",
                    c"threat_label",
                    c"threat_checkbox",
                ],
            )?;
        }
        // The page writer can post an opinion cache correction (0x2ec3).
        // Only the inner formatter is safe during snapshot capture.
        if super::describe_opinions(m, ctx)? && ctx.player.valid() {
            for (name, source, other) in [(c"relation_value", c, ctx.player), (c"relation_value_2", ctx.country, target)] {
                let (_, bytes) = game_string::written(m, |out| super::OPINION_LINES.target().call(m, [source.addr(), other.0 as usize, out, 0]))?;
                let main = trim(m, &bytes)?;
                if !main.is_empty() {
                    tips.push((name, Tip::from(main)));
                }
            }
        }
    }
    Ok(tips.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CountryTable, NativeWorld};
    use eu4_harmony_core_native::test_image::{Image, Object};

    #[test]
    fn both_opinion_directions_bypass_the_page_writer() {
        const FRA: Tag = Tag(0x0100_0001_0041_5246);
        const ENG: Tag = Tag(0x0100_0002_0047_4e45);
        extern "C" fn page(_: usize, out: usize, _: usize) -> usize {
            // A nonempty result makes every name passed to HOVER observable.
            unsafe { game_string::set_inline(out as *mut u8, b"page") };
            out
        }
        extern "C" fn describe(source: usize, other: usize, out: usize, counting: usize) -> usize {
            let lines: &[u8] = match (source, Tag(other as u64), counting) {
                (2, FRA, 0) => b"\nENG to FRA ",
                (1, ENG, 0) => b" FRA to ENG\n",
                _ => b"",
            };
            unsafe { game_string::set_inline(out as *mut u8, lines) };
            0
        }
        let image = Image::new();
        crate::domain::internal::tooltip::install_test_trim(&image);
        image.function(diplomacy_page::HOVER, page as *const ()).function(super::super::OPINION_LINES.target().rva(), describe as *const ());
        let world = Object::new(super::super::OPINION_PLAYER_ACTIVE + 1);
        let ctx = Ctx {
            country: Country::from_addr(1).unwrap(),
            countries: CountryTable::from_addr(1).unwrap(),
            world: NativeWorld::from_addr(world.at()).unwrap(),
            player: FRA,
            date: 0,
        };
        let capture = |ctx: &Ctx| {
            let tips = read(image.memory(), ctx, Country::from_addr(2).unwrap(), ENG, &mut header::Header::default(), Tab::Actions).unwrap();
            assert!(tips.iter().any(|(name, tip)| *name == c"button_view_player_country" && tip.main.as_bytes() == b"page"));
            tips.into_vec().into_iter().filter(|(name, _)| [c"relation_value", c"relation_value_2"].contains(name)).collect::<Vec<_>>()
        };
        let tips = capture(&ctx);
        assert_eq!(tips.len(), 2);
        for (name, expected) in [(c"relation_value", b"ENG to FRA"), (c"relation_value_2", b"FRA to ENG")] {
            let (_, tip) = tips.iter().find(|(key, _)| *key == name).unwrap();
            assert_eq!(tip.main.as_bytes(), expected);
            assert!(tip.delayed.is_empty());
        }
        world.set(super::super::OPINION_CHECK_PLAYER, &[1]);
        assert!(capture(&ctx).is_empty());
    }
}
