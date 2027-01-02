//! Reconcile only changed visuals. A missing label remains pending, including
//! when the same publication is projected again.
use super::format::*;
use super::*;
use crate::reconciler::{ButtonNode, Click, IconNode, LabelNode, TipSpec, Visibility};
use eu4_harmony_core_native::{
    game_heap,
    game_string::with_string,
    objects::{campaign::functions::QUEUE_POPUP, gui::window_gui},
};

const LEGITIMACY: [(LegitimacyKind, &CStr, &CStr); 5] = [
    (LegitimacyKind::HordeUnity, c"icon_unity", c"text_unity"),
    (LegitimacyKind::Meritocracy, c"icon_meritocracy", c"text_meritocracy"),
    (LegitimacyKind::Devotion, c"icon_dev", c"text_dev"),
    (LegitimacyKind::RepublicanTradition, c"icon_rep", c"text_rep"),
    (LegitimacyKind::Legitimacy, c"icon_leg", c"text_leg"),
];

impl Pass<'_, '_> {
    pub(super) fn text(&mut self, values: &mut Values, window: usize, name: &'static CStr, bytes: &[u8]) -> Result<()> {
        let w = self.view.widgets();
        w.check()?;
        if values.texts.get(name).is_some_and(|old| old == bytes) {
            return Ok(());
        }
        if let Some(window) = GuiWindow::from_addr(window) {
            let node = LabelNode::new(name, Some(bytes), TipSpec::Empty);
            if self.view.at_window(window).field(node)? {
                values.texts.insert(name, bytes.to_vec());
                return Ok(());
            }
        }
        w.missing_text.set(true);
        Ok(())
    }

    fn child(&self, name: &[u8], show: Option<bool>) -> Result<usize> {
        let w = self.view.widgets();
        w.check()?;
        let child = with_string(w.m, name, |at| w.call(self.view.window().addr(), GuiWindow::FIND_WINDOW, &[self.view.window().addr(), at, 1]))?;
        if let Some(show) = show.filter(|_| child != 0) {
            let gui = child + GuiWindow::GUI;
            w.set(gui, if show { window_gui::SHOW } else { window_gui::HIDE }, &[gui])?;
        }
        Ok(child)
    }

    pub(super) fn sprite(&mut self, window: usize, slot: usize, name: &CStr, base: &str, golden: bool) -> Result<()> {
        let Some(window) = GuiWindow::from_addr(window) else { return Ok(()) };
        let mut view = self.view.at_window(window);
        let key = if golden { format!("{base}_golden") } else { base.to_owned() };
        if slot == GuiWindow::FIND_ICON {
            // Replacing a single-frame icon leaves the sprite setter's -1 sentinel.
            view.image(IconNode::new(name, TipSpec::Empty).sprite(key.as_bytes()).frame(Some(1)))?;
        } else {
            let button = view.widgets().find(window.addr(), GuiWindow::FIND_BUTTON, name)?;
            if button != 0 {
                let node = ButtonNode::new(name, Click::Inactive, TipSpec::Empty).sprite(key.as_bytes());
                view.button_at(Button(button), node, |_, _| Ok(()))?;
            }
        }
        Ok(())
    }

    fn age_and_subject(&mut self, v: &mut Values, b: &PublishedTopbar) -> Result<()> {
        let main = self.view.window().addr();
        let w = self.view.widgets();
        let subject = match b.liberty_desire_milli {
            Some(value) => Subject::Liberty(value / 1000),
            None => Subject::Projection(b.power_projection_milli / 1000),
        };
        let golden = b.in_golden_age;
        let swap = v.golden != Some(golden);
        if swap
            || v.subject != Some(subject)
            || !v.texts.contains_key(match subject {
                Subject::Liberty(_) => c"topbar_liberty_value",
                Subject::Projection(_) => c"text_powerprojection",
            })
        {
            let liberty = matches!(subject, Subject::Liberty(_));
            let switch = v.subject.is_none_or(|old| matches!(old, Subject::Liberty(_)) != liberty);
            let desire = self.child(b"liberty_desire_topbar", switch.then_some(liberty))?;
            let projection = self.child(b"powerprojection_topbar", switch.then_some(!liberty))?;
            match subject {
                Subject::Liberty(value) => self.text(v, desire, c"topbar_liberty_value", value.to_string().as_bytes())?,
                Subject::Projection(value) => self.text(v, projection, c"text_powerprojection", &signed(value, false))?,
            }
            if swap {
                for child in [desire, projection] {
                    self.sprite(child, GuiWindow::FIND_ICON, c"topbar_liberty_overlay", "GFX_topbar_liberty_overlay", golden)?;
                }
            }
            let active = if liberty { desire } else { projection };
            v.subject = (active != 0).then_some(subject);
        }
        if swap {
            for (slot, name, base) in [
                (GuiWindow::FIND_ICON, c"button_base", "GFX_age_frame_addon"),
                (GuiWindow::FIND_BUTTON, c"current_age_button", "GFX_age_button"),
                (GuiWindow::FIND_ICON, c"topbar_upper_left_bg", "GFX_topbar_bg"),
                (GuiWindow::FIND_ICON, c"topbar_upper_left_bg2", "GFX_topbar_portrait_value_bg"),
            ] {
                self.sprite(main, slot, name, base, golden)?;
            }
            w.check()?;
            // Native refresh compares this byte on return to synchronous play.
            w.m.write(w.m.at(GOLDEN), &[u8::from(golden)])?;
        }
        v.golden = Some(golden);
        self.text(v, main, c"age_title", b.age_title.as_bytes())?;
        let frame = b.age_icon_frame.raw();
        if v.age != Some(frame) {
            w.check()?;
            let age = w.m.ptr(self.top + AGE_ICON)?;
            if age != 0 {
                w.frame(FrameTarget::Icon(Icon(age)), frame)?;
                v.age = Some(frame);
            }
        }
        Ok(())
    }

    fn delta(&self, offset: usize, value: i32, slot: usize, name: &CStr) -> Result<()> {
        let w = self.view.widgets();
        let m = w.m;
        w.check()?;
        let address = self.top + offset;
        if m.i32(address)? == value {
            return Ok(());
        }
        let initialized = m.u8(self.top + INITIALIZED)? != 0;
        m.write(address, &value.to_le_bytes())?;
        if !initialized {
            return Ok(());
        }
        let icon = w.find(self.view.window().addr(), slot, name)?;
        if icon == 0 {
            return Ok(());
        }
        w.check()?;
        let storage = game_heap::new(m, NOTIFICATION_SIZE)?;
        if storage == 0 {
            return Ok(());
        }
        let popup = match NOTIFICATION.call(m, [storage, icon]) {
            Ok(popup) => popup,
            Err(e) => {
                game_heap::delete(m, storage, NOTIFICATION_SIZE)?;
                return Err(e);
            }
        };
        // The queue owns the allocation even if it rejects a duplicate.
        QUEUE_POPUP.call(m, [self.view.idler().addr(), popup])?;
        Ok(())
    }

    pub(super) fn apply(&mut self, v: &mut Values, speed: usize, b: &PublishedTopbar) -> Result<()> {
        let main = self.view.window().addr();
        let w = self.view.widgets();
        self.text(v, main, c"PlayerNationText", b.player_nation_text.as_bytes())?;
        if v.glow != Some(b.player_shield_glow) {
            let node = IconNode::new(c"player_shield_glow", TipSpec::Empty).show(Visibility::Element(b.player_shield_glow));
            if self.view.image(node)? {
                v.glow = Some(b.player_shield_glow);
            }
        }
        if v.gold != Some(b.net_balance_negative) {
            let node = IconNode::new(c"icon_gold", TipSpec::Empty).frame(Some(1 + i32::from(b.net_balance_negative)));
            if self.view.image(node)? {
                v.gold = Some(b.net_balance_negative);
            }
        }
        self.text(v, main, c"text_gold", treasury(b.treasury_milli).as_bytes())?;
        self.text(v, main, c"text_manpower", personnel(b.manpower).as_bytes())?;
        self.text(v, main, c"text_sailors", personnel(b.sailors).as_bytes())?;
        self.text(v, main, c"text_corruption", corruption(b.corruption_milli).to_string().as_bytes())?;
        self.text(v, main, c"text_stability", &signed(b.stability, true))?;
        self.delta(STABILITY, b.stability, GuiWindow::FIND_ICON, c"icon_stability")?;
        self.text(v, main, c"text_prestige", &signed(b.prestige_milli / 1000, false))?;
        self.age_and_subject(v, b)?;
        government_reforms(w, self.view.idler().addr(), b.government_reforms)?;
        for (kind, icon, text) in LEGITIMACY {
            let show = b.legitimacy_kind == Some(kind);
            if v.legitimacy != Some(b.legitimacy_kind) {
                let visibility = Visibility::Element(show);
                self.view.image(IconNode::new(icon, TipSpec::Empty).show(visibility))?;
                self.view.field(LabelNode::new(text, None, TipSpec::Empty).show(visibility))?;
            }
            if show {
                self.text(v, main, text, &legitimacy(kind, b.legitimacy_equivalent_milli))?;
            }
        }
        v.legitimacy = Some(b.legitimacy_kind);
        for (i, pool) in [b.colonists, b.merchants, b.missionaries, b.diplomats].into_iter().enumerate() {
            let (icon, text) = ENVOYS[i];
            self.text(v, main, text, &envoy(pool))?;
            self.delta(FREE[i], pool.free as i32, GuiWindow::FIND_BUTTON, icon)?;
        }
        for (name, n, cap) in
            [(c"text_ADM", b.adm_power, b.adm_power_cap), (c"text_DIP", b.dip_power, b.dip_power_cap), (c"text_MIL", b.mil_power, b.mil_power_cap)]
        {
            self.text(v, main, name, &power(n, cap))?;
        }
        self.text(v, speed, c"text_score", &colored(if b.score_all_ranks_green { b'G' } else { b'W' }, b.score, false))?;
        self.text(v, speed, c"text_score_rank", b.score_rank_text.as_bytes())?;
        w.check()?;
        if w.m.u8(self.top + INITIALIZED)? == 0 {
            w.m.write(self.top + INITIALIZED, &[1])?;
        }
        Ok(())
    }
}
