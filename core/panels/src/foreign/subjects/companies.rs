use super::*;
use eu4_harmony_core_domain::foreign::Company;
use eu4_harmony_core_native::{
    objects::{GuiButton, GuiSignal},
    points::Point,
};
use std::cmp::Ordering;

const FLAG_RECEIVER: usize = GuiButton::SIGNAL + GuiSignal::AFTER_LISTENERS;
pub(in crate::foreign) fn company_points() -> Vec<Point> {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Row {
    Country(Tag),
    Company(panels::ProvinceId),
}

impl<'a> Entry<'a> {
    pub(super) fn spec(self, index: usize) -> RowSpec<'static> {
        match self.key() {
            Row::Country(tag) => RowSpec::new(index, b"subject_item").slot(tag.0),
            Row::Company(province) => RowSpec::new(index, b"subject_trade_company_item").slot(province.get() as u64),
        }
    }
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
        self.sort.compare(&a, &b, |column, a, b| match column {
            Sort::Kind => a.kind().cmp(b.kind()),
            Sort::Name => a.name().cmp(b.name()),
            sort => a.value(sort).cmp(&b.value(sort)),
        })
    }

    pub(super) fn sorted_rows<'a>(&self, data: &'a Subjects) -> Vec<Entry<'a>> {
        // 0xf59ea0 appends companies before subjects and sorts stably, even while
        // 0xf50d20 hides subjects_listbox in overlord mode.
        let mut rows = data.companies.iter().map(Entry::Company).chain(data.entries.iter().map(Entry::Subject)).collect::<Vec<_>>();
        rows.sort_by(|&a, &b| self.compare(a, b));
        rows
    }
}

impl View<'_, '_> {
    pub(super) fn company_row(&mut self, company: &Company) -> Result<()> {
        let idler = self.idler().addr();
        let viewer = self.actor();
        for name in [c"flag", c"subject_company_icon"] {
            let w = self.widgets();
            let Some(icon) = w.icon(self.window().addr(), name)? else { continue };
            self.image_at(icon, IconNode::new(name, &company.name.tip), |w, icon| {
                if name == c"flag" {
                    w.icon_shield(idler, icon, viewer)?;
                    w.detach_diplomacy(idler, icon.0)?;
                    w.check()?;
                    w.m.write(icon.0 + FLAG_RECEIVER, &CLICKS.receiver(w.m).to_le_bytes())?;
                } else {
                    CLICKS.subscribe(w, icon)?;
                }
                w.set(icon.0, GuiButton::SET_LEFT_CLICK, &[icon.0, 1])
            })?;
            self.fallback_binding(DisplayedObjectId::from_addr(icon.0), Binding::Center(company.province));
        }
        self.metric(c"name", Some(&company.name))?;
        self.metric(c"income", Some(&company.payment))?;
        let merchant = company.merchant.as_ref();
        self.paint(IconNode::new(c"icon_strong_merchant", merchant).show(Scripted(merchant.is_some())), |w, icon| {
            if merchant.is_some() {
                w.set(icon.0, BONUS_STATE, &[icon.0, if company.strong { 0 } else { 3 }])?;
            }
            Ok(())
        })?;
        let click = company.promote(viewer).map_or(Click::Inactive, |command| available(Some(Binding::Order(command))));
        self.button(ButtonNode::new(c"promote_investments_button", click, company.investment.as_ref()).show(Scripted(company.investment.is_some())))?;
        let glow = IconNode::new(c"promote_investments_button_glow", TipSpec::Empty).show(Scripted(company.investment.is_some() && company.promoting));
        self.paint(glow, |w, icon| w.set(icon.0, GuiButton::SET_LEFT_CLICK, &[icon.0, 0]))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{panels, Page};
    use super::*;
    use eu4_harmony_core_domain::{foreign::Metric, ProvinceId, Tip};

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
        let subject =
            Subject { name: GameText::from_bytes("B").unwrap(), kind: GameText::from_bytes("B").unwrap(), bonus_sort: 5, liberty: 1000, ..Default::default() };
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
            state.sort.by = sort;
            for reverse in [true, false] {
                state.sort.descending = reverse;
                let rows = state.sorted_rows(&data);
                assert_eq!(rows.len(), 2);
                assert_ne!(rows[0].key(), rows[1].key());
                assert_eq!(matches!(rows[0].key(), Row::Company(_)), company_first == reverse, "{sort:?}");
            }
        }
        data.companies[0].strong = false;
        state.sort.by = Sort::Bonus;
        assert_eq!(Entry::Company(&data.companies[0]).value(state.sort.by), 1);
        state.overlord_mode = true;
        assert_eq!(state.sorted_rows(&data).len(), 2);
    }
}
