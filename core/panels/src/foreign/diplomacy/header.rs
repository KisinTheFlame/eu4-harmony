use super::*;
use crate::foreign::subjects::SUBJECT_SPRITE_SLOT;
use crate::widgets::ORIGINAL_POSITION;
use eu4_harmony_core_domain::foreign::Diplomacy;
use eu4_harmony_core_domain::input::GuiPos;
use eu4_harmony_core_native::{game_string, points::Point};

pub(in crate::foreign) fn points() -> Vec<Point> {
    vec![Point::keep(0xefd9eb, "8b 91 2c 02 00 00 8b 81 28 02 00 00", "Country name and title positions before the religion adjustment")
        .uses(&[ORIGINAL_POSITION + 4, ORIGINAL_POSITION])]
}

fn title_position(original: GuiPos, second_icon: bool) -> GuiPos {
    let [x, y] = original.xy();
    GuiPos::new(if second_icon { x } else { x.saturating_sub(20) }, y)
}

impl View<'_, '_> {
    pub(super) fn header(&mut self, owner: usize, s: &Diplomacy) -> Result<()> {
        let h = &s.header;
        let own = self.actor() == s.target;
        let node = shield(c"countryshield", s.target, available(Some(Binding::CenterOpt(h.capital))), TipSpec::Empty).show(Visibility::Keep);
        self.paint_button(node, |w, b| w.set(b.0, GuiElement::INDEX, &[b.0, 0]))?;
        let w = self.widgets();
        for (name, show) in [
            (c"countryshield_glow", h.glow),
            (c"member_of_HRE", h.hre),
            (c"government_rank_2", false),
            (c"num_relations_icon", own),
            (c"num_relations_bg", own),
            (c"reputation_icon", own),
            (c"reputation_bg", own),
            (c"improve_relation_icon", own),
            (c"improve_relation_bg", own),
            (c"relation_bg", !own),
            (c"relation_bg_2", !own),
        ] {
            self.image(IconNode::new(name, TipSpec::Empty).show(Scripted(show)))?;
        }
        for (name, frame) in [
            (c"government_rank", Some(h.rank)),
            (c"religion_icon", Some(h.religion)),
            (c"secondary_religion_icon", h.secondary),
            (c"techgroup_icon", Some(h.tech_group)),
            (c"personality_icons_strip", Some(h.personality)),
            (c"monarch_gender", h.ruler_gender),
            (c"heir_gender", h.heir_gender),
        ] {
            self.image(IconNode::new(name, TipSpec::Empty).frame(frame).show(Scripted(frame.is_some())))?;
        }
        for (name, relation) in [(c"attitude_icons_strip", &h.towards), (c"attitude_icons_strip02", &h.from)] {
            self.image(IconNode::new(name, TipSpec::Empty).frame(relation.as_ref().and_then(|d| d.attitude)).show(Scripted(relation.is_some())))?;
        }
        self.paint(IconNode::new(c"religious_school_icon", TipSpec::Empty).show(Scripted(h.school.is_some())), |w, icon| {
            if let Some(sprite) = &h.school {
                game_string::with_string(w.m, sprite.as_bytes(), |key| w.set(icon.0, SUBJECT_SPRITE_SLOT, &[icon.0, key]))?;
            }
            Ok(())
        })?;
        // Moving the live position repeatedly would drift left. The renderer
        // retains the original position from the effective .gui separately.
        for (name, value) in [(c"label_nation", &s.name), (c"label_fog", &h.title)] {
            if let Some(label) = w.label(self.window().addr(), name)? {
                let mut node = LabelNode::new(name, Some(value.as_bytes()), TipSpec::Empty);
                node.position = w.original_position(label)?.map(|pos| title_position(pos, h.secondary.is_some() || h.school.is_some()));
                self.field_at(label, node)?;
            }
        }
        for (name, value) in [
            (c"label_ruler", &h.ruler),
            (c"ruler_adm_value", &h.ruler_adm),
            (c"ruler_dip_value", &h.ruler_dip),
            (c"ruler_mil_value", &h.ruler_mil),
            (c"cultures_value", &h.cultures),
            (c"adm_value", &h.adm),
            (c"dip_value", &h.dip),
            (c"mil_value", &h.mil),
            (c"ideas_value", &h.ideas),
            (c"policies_value", &h.policies),
            (c"revanchism_value", &h.revanchism),
            (c"score_value", &h.score),
            (c"corruption_value", &h.corruption),
            (c"spy_value", &h.spy),
            (c"prestige_value", &h.prestige),
            (c"stability_value", &h.stability),
            (c"land_forcelimit_value", &h.forces.land),
            (c"naval_forcelimit_value", &h.forces.navy),
            (c"manpower_value", &h.forces.manpower),
        ] {
            self.label(name, value)?;
        }
        // Hidden controls keep their text, except for improve relations
        // which the page always refreshes, even on a foreign country. When
        // opening a foreign target from a viewer-targeted page, 0xf002c0 runs
        // one viewer refresh before 0xf01870 switches to the foreign country.
        let write_own_stats = own || super::super::take_seeded_diplomacy_header(owner, self.actor());
        for (name, value, show) in [
            (c"improve_relation_value", Some(&h.improve), own),
            (c"num_relations_value", write_own_stats.then_some(&h.slots), own),
            (c"reputation_value", write_own_stats.then_some(&h.reputation), own),
            (c"relation_value", h.towards.as_ref().map(|d| &d.opinion), !own),
            (c"relation_value_2", h.from.as_ref().map(|d| &d.opinion), !own),
            (c"monarch_heir_name", h.heir.as_ref(), h.heir.is_some()),
            (c"monarch_heir_label", None, h.heir_info.is_some()),
            (c"monarch_heir_info", h.heir_info.as_ref(), h.heir_info.is_some()),
            (c"election_info", h.election.as_ref(), h.election.is_some()),
        ] {
            self.field(LabelNode::new(name, value.map(GameText::as_bytes), TipSpec::Empty).show(Scripted(show)))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_titles_follow_their_own_anchor_and_the_extra_religion_icon() {
        for [x, y] in [[132, 123], [132, 145], [179, 87]] {
            let anchor = GuiPos::new(x, y);
            assert_eq!(title_position(anchor, false).xy(), [x - 20, y]);
            assert_eq!(title_position(anchor, true).xy(), [x, y]);
        }
    }
}
