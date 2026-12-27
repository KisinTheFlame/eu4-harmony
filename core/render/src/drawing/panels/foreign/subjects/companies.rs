use super::{Binding, DisplayedObjectId, GameText, Paint, Row, Sort, State, Subject, Subjects, BONUS_STATE, CLICKS};
use crate::drawing::panels::tooltips::TipSet;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    objects::{GuiButton, GuiSignal},
    points::Point,
};
use eu4_harmony_core_world::domain::foreign::Company;
use std::cmp::Ordering;

const FLAG_RECEIVER: usize = GuiButton::SIGNAL + GuiSignal::AFTER_LISTENERS;
pub(in crate::drawing::panels::foreign) fn company_points() -> Vec<Point> {
    vec![
        Point::keep(0xf61735, "48 8d 88 c8 00 00 00 48 8b 01 48 8b d3 ff 50 08", "Trade company icon click signal")
            .uses(&[GuiButton::SIGNAL, GuiSignal::SUBSCRIBE]),
        Point::keep(0xf61759, "48 89 98 e8 00 00 00", "Trade company flag click receiver").uses(&[FLAG_RECEIVER]),
        Point::keep(0x1593270, "48 8b 49 20", "Direct click receiver after the signal listeners").uses(&[GuiSignal::AFTER_LISTENERS]),
        Point::keep(0xf61c86, "ff 90 60 02 00 00", "Trade company merchant icon state").uses(&[BONUS_STATE]),
    ]
}

#[derive(Clone, Copy)]
pub(super) enum Entry<'a> {
    Subject(&'a Subject),
    Company(&'a Company),
}

impl<'a> Entry<'a> {
    pub(super) fn key(self) -> Row {
        match self {
            Self::Subject(s) => Row::Country(s.tag),
            Self::Company(c) => Row::Company(c.province),
        }
    }

    fn name(self) -> &'a GameText {
        match self {
            Self::Subject(s) => &s.name,
            Self::Company(c) => &c.region,
        }
    }

    fn kind(self) -> &'a GameText {
        match self {
            Self::Subject(s) => &s.kind,
            Self::Company(c) => &c.region,
        }
    }

    fn value(self, sort: Sort) -> i32 {
        match self {
            Self::Subject(s) => match sort {
                Sort::Income => s.income,
                Sort::Tariff => s.efficiency_sort,
                Sort::Bonus => s.bonus_sort,
                Sort::TradePower => s.trade_power,
                Sort::Relation => i32::from(s.relation),
                Sort::Liberty => s.liberty,
                Sort::Army => s.troops,
                Sort::Action => s.ongoing.len() as i32,
                _ => unreachable!(),
            },
            Self::Company(c) => match sort {
                Sort::Liberty => 0,
                Sort::Bonus => {
                    if c.strong {
                        10
                    } else {
                        1
                    }
                }
                Sort::TradePower => c.trade_power,
                Sort::Tariff => c.efficiency_sort,
                // The income label is real, but its sort accessor is the
                // same sentinel as the other absent metrics (0xf4d170).
                _ => -1000,
            },
        }
    }
}

impl State {
    pub(super) fn compare(&self, a: Entry<'_>, b: Entry<'_>) -> Ordering {
        let order = match self.sort {
            Sort::Kind => a.kind().cmp(b.kind()),
            Sort::Name => a.name().cmp(b.name()),
            sort => a.value(sort).cmp(&b.value(sort)),
        };
        if self.reverse {
            order.reverse()
        } else {
            order
        }
    }

    pub(super) fn sorted_rows<'a>(&self, data: &'a Subjects) -> Vec<Entry<'a>> {
        // 0xf59ea0 appends companies before subjects and sorts stably, even while
        // 0xf50d20 hides subjects_listbox in overlord mode.
        let mut rows = data.companies.iter().map(Entry::Company).chain(data.entries.iter().map(Entry::Subject)).collect::<Vec<_>>();
        rows.sort_by(|&a, &b| self.compare(a, b));
        rows
    }
}

impl Paint<'_> {
    pub(super) fn company_row(&mut self, w: usize, company: &Company) -> Result<()> {
        for name in [c"flag", c"subject_company_icon"] {
            let Some(icon) = self.widgets.icon(w, name)? else { continue };
            if name == c"flag" {
                self.widgets.icon_shield(self.idler, icon, self.display.viewer)?;
                self.widgets.detach_diplomacy(self.idler, icon.0)?;
                self.widgets.check()?;
                self.widgets.m.write(icon.0 + FLAG_RECEIVER, &CLICKS.receiver(self.widgets.m).to_le_bytes())?;
            } else {
                CLICKS.subscribe(&self.widgets, icon)?;
            }
            self.widgets.set(icon.0, GuiButton::SET_LEFT_CLICK, &[icon.0, 1])?;
            self.wanted.insert(DisplayedObjectId::from_addr(icon.0), Binding::Center(company.province));
            self.tips.tip(icon.0, &company.name.tip);
        }
        self.metric(w, c"name", Some(&company.name))?;
        self.metric(w, c"income", Some(&company.payment))?;
        if let Some(icon) = self.widgets.icon(w, c"icon_strong_merchant")? {
            self.widgets.scripted(icon.0, company.merchant.is_some())?;
            if let Some(tip) = &company.merchant {
                self.widgets.set(icon.0, BONUS_STATE, &[icon.0, if company.strong { 0 } else { 3 }])?;
                self.tips.tip(icon.0, tip);
            }
        }
        if let Some(button) = self.widgets.button(w, c"promote_investments_button")? {
            self.widgets.scripted(button.0, company.investment.is_some())?;
            if let Some(tip) = &company.investment {
                self.tips.tip(button.0, tip);
            }
            if let Some(command) = company.promote(self.display.viewer) {
                self.bind(button, Binding::Order(command))?;
            }
        }
        if let Some(glow) = self.widgets.icon(w, c"promote_investments_button_glow")? {
            self.widgets.scripted(glow.0, company.investment.is_some() && company.promoting)?;
            self.widgets.set(glow.0, GuiButton::SET_LEFT_CLICK, &[glow.0, 0])?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{panels, Page};
    use super::*;
    use eu4_harmony_core_world::domain::{foreign::Metric, ProvinceId, Tip};

    fn company() -> Company {
        Company {
            province: ProvinceId::new(183).unwrap(),
            name: Metric { label: GameText::from_bytes("Z").unwrap(), tip: Tip::default() },
            region: GameText::from_bytes("A").unwrap(),
            payment: Metric { label: GameText::from_bytes("20.00").unwrap(), tip: Tip::default() },
            efficiency_sort: 51000,
            trade_power: 13000,
            strong: true,
            merchant: Some(Tip::default()),
            promoting: false,
            investment: None,
        }
    }

    #[test]
    fn investment_requires_dlc_and_changes_binding_when_the_toggle_changes() {
        let mut row = company();
        let actor = panels::Tag(0x0100_0001_0041_5246);
        assert!(row.promote(actor).is_none());
        row.investment = Some(Tip::default());
        let enable = row.promote(actor).unwrap();
        row.promoting = true;
        assert_ne!(row.promote(actor).unwrap(), enable);
    }

    #[test]
    fn mixed_rows_keep_distinct_targets_and_native_company_sort_values() {
        let mut subject = Subject::default();
        subject.name = GameText::from_bytes("B").unwrap();
        subject.kind = GameText::from_bytes("B").unwrap();
        subject.bonus_sort = 5;
        subject.liberty = 1000;
        let mut data = Subjects { companies: Box::new([company()]), entries: Box::new([subject]), ..Subjects::default() };
        let mut state = State::for_page(Page::Subjects);
        for (sort, company_first) in [
            (Sort::Name, false),
            (Sort::Kind, false),
            (Sort::Bonus, true),
            (Sort::Liberty, false),
            (Sort::Tariff, true),
            (Sort::TradePower, true),
            (Sort::Income, false),
            (Sort::Relation, false),
            (Sort::Army, false),
            (Sort::Action, false),
        ] {
            state.sort = sort;
            for reverse in [true, false] {
                state.reverse = reverse;
                let rows = state.sorted_rows(&data);
                assert_eq!(rows.len(), 2);
                assert_ne!(rows[0].key(), rows[1].key());
                assert_eq!(matches!(rows[0].key(), Row::Company(_)), company_first == reverse, "{sort:?}");
            }
        }
        data.companies[0].strong = false;
        state.sort = Sort::Bonus;
        assert_eq!(Entry::Company(&data.companies[0]).value(state.sort), 1);
        state.overlord_mode = true;
        assert_eq!(state.sorted_rows(&data).len(), 2);
    }
}
