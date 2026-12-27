//! Expense rows must be present before the first pricing sample. Pricing
//! and the eventual budget projection share the same managed list.
use super::*;
use eu4_harmony_core_domain::development::{Amount, Budget, WarTaxes};
use eu4_harmony_core_native::objects::GuiScrollbar;

const SLIDERS: [usize; 5] = [sliders::COLONIAL_SLIDER, sliders::MISSIONARY_SLIDER, sliders::CORRUPTION_SLIDER, sliders::LAND_SLIDER, sliders::NAVAL_SLIDER];

const EXPENSES: &[u8] = b"expenses_listbox";
const FIRST_SLIDER: usize = 5;

fn expense_rows() -> impl Iterator<Item = RowSpec<'static>> {
    (0..FIRST_SLIDER + SLIDERS.len()).flat_map(|index| {
        let value = RowSpec::new(index * 2, b"countryeconomyview_listitem");
        let slider = (index >= FIRST_SLIDER).then(|| RowSpec::new(index * 2 + 1, b"countryeconomyview_listitem_slider"));
        std::iter::once(value).chain(slider)
    })
}

// The page retains pointers to the entries even while it is hidden.
pub(super) fn clear_slots(m: &Memory, page: usize) {
    for slot in SLIDERS {
        let _ = m.write(page + slot, &[0; 2 * size_of::<usize>()]);
    }
}

impl View<'_, '_> {
    fn maintenance(&mut self, page: usize, settings: EconomySliders, mut seed: bool) -> Result<()> {
        let mut value = None;
        let mut has_sliders = false;
        self.rows(ListSpec::list(EXPENSES), expense_rows(), |row, i| {
            let Some(offset) = i.checked_sub(FIRST_SLIDER) else { return Ok(()) };
            if offset.is_multiple_of(2) {
                value = Some(row.list_entry()?);
            } else {
                has_sliders = true;
                let slot = SLIDERS[offset / 2];
                let entry = value.take().ok_or("missing expense entry")?;
                if row.memory().ptr(page + slot + 8)? != entry.addr() {
                    sliders::install(row.widgets(), page, slot, row.window().addr(), entry.addr())?;
                    seed = true;
                }
            }
            Ok(())
        })?;
        if seed && has_sliders {
            sliders::seed(self.widgets(), page, settings)?;
        }
        Ok(())
    }

    pub(super) fn price(&mut self, state: &mut State, page: usize, lease: &PublicationLease<'_>, seed: bool, pricing: Option<Pricing>) -> Result<()> {
        let m = self.memory();
        let actor = self.actor();
        let settings = lease.player().economy_sliders;
        self.maintenance(page, settings, seed)?;
        let sample = Sample { controls: sliders::read_control_slots(m, page)?, sliders: sliders::read_slider_values(m, page)? };
        if let Some(step) = pricing {
            if step != Pricing::Balance || state.sample != Some(sample) || state.balanced_root != Some(lease.root()) {
                economy::price(m, page, step)?;
                state.balanced_root = (step == Pricing::Balance).then_some(lease.root());
            }
        } else if !sliders::applying_writeback() {
            let mut balanced = false;
            for action in sample.projection(actor, state.sample) {
                balanced |= matches!(action, EconomyPricingAction::BalanceUpdate { .. });
                crate::preview(crate::Selection { last: Page::Economy as usize, open: true }, action)?;
            }
            if balanced {
                state.balanced_root = Some(lease.root());
            }
        }
        state.sample = Some(sample);
        state.preview = (sample.controls.all_present() && sample.sliders != settings).then(|| sample.sliders.into());
        Ok(())
    }

    fn amount(&mut self, a: &Amount) -> Result<()> {
        self.label(c"name", &a.name)?;
        self.label_tip(c"value", &a.value, &a.tooltip)?;
        self.label_tip(c"value2", &a.secondary, &a.secondary_tooltip)
    }

    fn expense(&mut self, page: usize, expenses: &[Amount], i: usize) -> Result<()> {
        let offset = i.checked_sub(FIRST_SLIDER);
        let index = offset.map_or(i, |n| FIRST_SLIDER + n / 2);
        let Some(amount) = expenses.get(index) else { return Ok(()) };
        let Some(n) = offset.filter(|n| !n.is_multiple_of(2)) else { return self.amount(amount) };
        let tip = &amount.slider_tip;
        for name in [c"name", c"value"] {
            self.field(LabelNode::new(name, None, tip))?;
        }
        let bar = self.memory().ptr(page + SLIDERS[n / 2])?;
        if bar != 0 {
            self.element_tip(DisplayedObjectId::from_addr(bar), tip);
            for child in [GuiScrollbar::THUMB, GuiScrollbar::TRACK, GuiScrollbar::DECREMENT, GuiScrollbar::INCREMENT] {
                self.element_tip(DisplayedObjectId::from_addr(self.memory().ptr(bar + child)?), tip);
            }
        }
        Ok(())
    }

    fn taxes(&mut self, page: usize, taxes: &WarTaxes) -> Result<()> {
        // Vanilla leaves this enabled so the player can read the reason.
        let intent =
            if taxes.eligible { Action::Post(Command::WarTaxes { expected_raised: taxes.raised, target_raised: !taxes.raised }) } else { Action::Ineligible };
        self.button(ButtonNode::local(c"raise_wartaxes", intent, &taxes.tip).frame(1 + i32::from(taxes.raised)))?;
        if page != 0 {
            let at = page + guards::PAGE_WAR_TAXES_INVERSE;
            let inverse = u8::from(!taxes.raised);
            if self.memory().u8(at)? != inverse {
                self.memory().write(at, &[inverse])?;
            }
        }
        Ok(())
    }

    pub(super) fn budget(&mut self, state: &mut State, page: usize, b: &Budget) -> Result<()> {
        for (name, value) in [(c"take_loan_sum", &b.loan_size), (c"autonomy", &b.autonomy), (c"treasury", &b.treasury), (c"mercantilism", &b.mercantilism)] {
            self.label(name, value)?;
        }
        let h = &b.hovers;
        for (name, value, tip) in [
            (c"incomes_total", &b.income_total, &h.incomes_total),
            (c"expenses_total", &b.expense_total, &h.expenses_total),
            (c"balance", &b.balance, &h.balance),
            (c"war_exhaustion", &b.war_exhaustion, &h.war_exhaustion),
            (c"inflation_info", &b.inflation, &h.inflation_info),
            (c"development_base", &b.development, &h.development_base),
        ] {
            self.label_tip(name, value, tip)?;
        }
        self.image(IconNode::new(c"inflation_dev_icon", &h.inflation_dev_icon).frame(Some(b.inflation_trend)))?;
        self.image(IconNode::new(c"inflation_linechart_bg", &h.inflation_linechart))?;
        self.paint(IconNode::new(c"inflation_linechart", &h.inflation_linechart), |w, icon| {
            if state.chart.as_ref().is_none_or(|(id, samples)| *id != icon.0 || *samples != b.inflation_history) {
                chart::show(w, icon.0, &b.inflation_history)?;
                state.chart = Some((icon.0, b.inflation_history.clone()));
            }
            Ok(())
        })?;
        self.list(b"incomes_listbox", b"countryeconomyview_listitem", 0..b.income.len(), |row, i| row.amount(&b.income[i]))?;
        self.rows(ListSpec::list(EXPENSES), expense_rows(), |row, i| row.expense(page, &b.expenses, i))?;
        self.taxes(page, &b.war_taxes)?;
        let debase = match &b.debase {
            Some(d) => ButtonNode::new(c"debase_currency", offer_click(&d.ordinary, d.shifted.as_ref()), d.ordinary.tip()),
            None => ButtonNode::new(c"debase_currency", Click::Inactive, TipSpec::Empty),
        };
        self.button(debase.show(Visibility::Scripted(b.debase.is_some())))?;
        self.offer(c"take_loan", &b.take)?;
        self.offer(c"repay_all_loans", &b.repay_all)?;
        self.offer(c"combat_inflation", &b.reduce)?;
        self.offer(c"go_bankrupt", &b.bankrupt)?;
        self.open_menu(c"repay_loan", Menu::Loans, !b.loans.is_empty(), &b.repay)?;
        if let Some(mut child) = self.drawer(b"countryeconomyview_repayloan", state.menu.is_open(Menu::Loans))? {
            child.label(c"title", &b.repay_title)?;
            let keys = b.loans.iter().map(|l| (l.id.kind as usize) << 32 | l.id.id as usize);
            child.list(b"loans_listbox", b"countryeconomyview_loanrepayitem", keys, |row, index| {
                let loan = &b.loans[index];
                row.label(c"loan_lender", &loan.lender)?;
                row.label(c"loan_amount_interest", &loan.amount)?;
                row.label(c"loan_expire", &loan.expiry)?;
                row.offer(c"pay_button", &loan.pay)
            })?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn war_taxes_keep_hover_and_only_sound_after_submission() {
        use crate::panels::{self, panel_bus, Revision, SessionId, Viewer, BUTTON};
        use crate::tooltips::HoverSource;
        use eu4_harmony_core_domain::Tip;
        use eu4_harmony_core_native::{
            objects::{
                gui::{classes, globals},
                GuiButton, GuiElement,
            },
            points::register_checked,
            test_image::{Image, Object},
        };
        extern "C" fn find(root: usize, name: *const std::ffi::c_char, out: &mut usize) -> usize {
            assert_eq!(unsafe { CStr::from_ptr(name) }, c"raise_wartaxes");
            *out = Memory { base: 0 }.ptr(root + 8).unwrap();
            1
        }
        extern "C" fn enable(button: usize, value: usize) {
            Memory { base: 0 }.write(button + GuiButton::TRANSPARENT, &[u8::from(value == 0)]).unwrap();
        }
        let _lock = panels::test_publication_lock();
        register_checked(&crate::testing::declared());
        let image = Image::new();
        let m = image.memory();

        image
            .u64(globals::MANAGER, 1)
            .u64(classes::WINDOW + 0x78, m.at(BUTTON) as u64)
            .u64(classes::BUTTON + GuiElement::ENABLE, enable as *const () as usize as u64)
            .u64(classes::BUTTON + GuiElement::FRAME, 0)
            .function(BUTTON.rva(), find as *const ());
        let button = Object::new(0x300).u64(0, m.at(classes::BUTTON) as u64).u8(GuiButton::TRANSPARENT, 1);
        let root = Object::new(0x100).u64(0, m.at(classes::WINDOW) as u64).u64(8, button.at() as u64);
        let page = Object::new(0x600);
        let actor = Tag(0x0100_0001_0041_5246);
        let bus = panel_bus();
        let context = bus.install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap().root();
        bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
        let _pass = GuiPassGuard::enter(m, None);
        let widgets = WidgetPass::new(m, &|| true);
        let mut canvas = HostReconciler::<Action>::default();
        let id = DisplayedObjectId::from_addr(button.at());
        let host = HostWindowId::from_addr(root.at());
        canvas.attach(m, host, context);
        let tip = Tip::new(GameText::from_bytes("Tax").unwrap(), GameText::from_bytes("Cost").unwrap());
        let mut previous = None;
        for (raised, eligible, active, queued, played) in [(false, false, false, 0, 0), (false, true, true, 1, 0), (true, true, false, 2, 1)] {
            bus.set_voice_active(active);
            let mut view = canvas.begin_pass(&widgets, IdlerId::from_addr(0)).unwrap();
            view.taxes(page.at(), &WarTaxes { raised, eligible, tip: tip.clone() }).unwrap();
            assert_eq!(canvas.pending_tip(id), Some(&tip.hover()));
            canvas.commit_bindings(|button, action| bind(Page::Economy, host, button, actor, action)).unwrap();
            assert_eq!(m.u8(button.at() + GuiButton::TRANSPARENT), Ok(0));
            assert_eq!(m.i32(button.at() + GuiButton::FRAME), Ok(1 + i32::from(raised)));
            assert_eq!(m.u8(page.at() + guards::PAGE_WAR_TAXES_INVERSE), Ok(u8::from(!raised)));
            if let Some(old) = previous.take() {
                assert!(!panels::PressCredential::valid_stamp(&old));
            }
            let action = crate::actions::Action::resolve(0, button.at()).unwrap();
            let credential = action.credential(m, id).unwrap();
            assert_eq!(action.is_local_gui(), !eligible);
            action.apply(m, 0, credential.press_stamp).unwrap();
            previous = Some(credential);
            assert_eq!(bus.metrics().pending_ordered_inputs, queued);
            assert_eq!(bus.played_count(), played);
        }
    }
}
