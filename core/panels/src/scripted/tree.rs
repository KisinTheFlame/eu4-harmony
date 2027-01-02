use super::*;

// Share the same bound across all lists and layers, including containers
// without a script and entries that no longer resolve to a live element.
#[derive(Default)]
struct Traversal {
    windows: BTreeMap<HostWindowId, VisitedWindow>,
    count: usize,
}

struct VisitedWindow {
    parent: HostWindowId,
    active: bool,
}

impl Traversal {
    fn charge(&mut self, count: i32) -> Result<usize> {
        let n = usize::try_from(count).map_err(|_| "negative scripted GUI list size")?;
        self.count = self.count.saturating_add(n);
        if self.count > MAX_SCRIPTED_GUI_CONTROLS {
            return Err("scripted GUI window tree exceeds maximum control count".into());
        }
        Ok(n)
    }

    fn child(&mut self, depth: usize) -> Result<()> {
        if depth >= MAX_SCRIPTED_GUI_DEPTH {
            return Err("scripted GUI window tree exceeds maximum recursion depth".into());
        }
        self.charge(1)?;
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct ControlList {
    data: usize,
    count: usize,
    find: usize,
    kind: CustomControlKind,
}

const BUTTONS: ControlList = ControlList { data: DEF_BUTTONS_DATA, count: DEF_BUTTONS_COUNT, find: WIN_FIND_BUTTON_SLOT, kind: CustomControlKind::Button };
const TEXT_BOXES: ControlList =
    ControlList { data: DEF_TEXTBOXES_DATA, count: DEF_TEXTBOXES_COUNT, find: WIN_FIND_TEXTBOX_SLOT, kind: CustomControlKind::TextBox };
const ICONS: ControlList = ControlList { data: DEF_ICONS_DATA, count: DEF_ICONS_COUNT, find: WIN_FIND_ICON_SLOT, kind: CustomControlKind::Icon };

struct LiveControl {
    id: DisplayedObjectId,
    name: ScriptedControlName,
}

impl ControlList {
    fn elements<'a>(self, m: &'a Memory, owner: usize, def: usize, traversal: &mut Traversal) -> Result<impl Iterator<Item = Result<LiveControl>> + 'a> {
        let start = m.ptr(def + self.data)?;
        let count = traversal.charge(m.i32(def + self.count)?)?;
        if count != 0 && start == 0 {
            return Err("scripted control list has no data".into());
        }
        Ok((0..count).filter_map(move |i| {
            let entry = start + i * game_string::OBJECT;
            match unsafe { call_vslot_1(m, owner, self.find, entry) } {
                Ok(0) => None,
                Ok(addr) => Some(read_name(m, entry).map(|name| LiveControl { id: DisplayedObjectId::from_addr(addr), name })),
                Err(error) => Some(Err(error)),
            }
        }))
    }
}

pub fn extract_scripted_window_tree_spec(m: &Memory, host: HostWindowId) -> Result<Option<ScriptedWindowTreeSpec>> {
    if host.is_null() || m.ptr(host.addr() + WINDOW_DEFINITION)? == 0 {
        return Ok(None);
    }
    let spec = extract_subtree_spec(m, host.addr(), 0, &mut Traversal::default(), &mut |_, _| Ok(()))?;
    Ok(Some(spec))
}

/// Names may repeat across windows. Confirm the actual hit element by identity,
/// using exactly the live definitions that feed the refresh request.
pub fn scripted_control_at(m: &Memory, host: HostWindowId, element: DisplayedObjectId) -> Result<Option<ScriptedControlRef>> {
    if host.is_null() || element.is_null() || m.ptr(host.addr() + WINDOW_DEFINITION)? == 0 {
        return Ok(None);
    }
    let mut matched = None;
    extract_subtree_spec(m, host.addr(), 0, &mut Traversal::default(), &mut |kind, control| {
        if control.id == element && matched.is_none() {
            let name = ContentKey::from_bytes(&control.name).map_err(|e| e.to_string())?;
            matched = Some(ScriptedControlRef { kind, name });
        }
        Ok(())
    })?;
    Ok(matched)
}

fn extract_subtree_spec(
    m: &Memory,
    owner: usize,
    depth: usize,
    total: &mut Traversal,
    visit: &mut impl FnMut(CustomControlKind, &LiveControl) -> Result<()>,
) -> Result<ScriptedWindowTreeSpec> {
    let def = m.ptr(owner + WINDOW_DEFINITION)?;
    let mut spec = ScriptedWindowTreeSpec::default();
    for (list, names) in [(BUTTONS, &mut spec.buttons), (TEXT_BOXES, &mut spec.text_boxes), (ICONS, &mut spec.icons)] {
        for resolved in list.elements(m, owner, def, total)? {
            let control = resolved?;
            visit(list.kind, &control)?;
            names.push(control.name);
        }
    }
    let mut sub_node = m.ptr(def + DEF_SUBWINDOWS_HEAD)?;
    while sub_node != 0 {
        total.child(depth)?;
        let child = unsafe { call_vslot_2(m, owner, WIN_FIND_SUBWINDOW_SLOT, sub_node, 1)? };
        if child != 0 {
            let child_def = m.ptr(child + WINDOW_DEFINITION)?;
            if child_def != 0 {
                let is_scripted = m.u8(child_def + DEF_IS_CUSTOM_WINDOW)? != 0;
                let name = read_name(m, sub_node)?;
                let subtree = extract_subtree_spec(m, child, depth + 1, total, visit)?;
                spec.children.push(ScriptedChildWindowSpec { name, is_scripted, subtree });
            }
        }
        sub_node = m.ptr(sub_node + SUBWINDOW_NODE_NEXT)?;
    }
    Ok(spec)
}

#[derive(Clone, Copy)]
pub(super) struct Projection {
    pub(super) host: HostWindowId,
    pub(super) scope: ScriptedHostScope,
    pub(super) lifetime: BindingLifetime,
    pub(super) publication: PublicationSeq,
}

impl Projection {
    fn control(self, owner_window: HostWindowId, control: LiveControl, kind: CustomControlKind, visible: bool) -> BoundScriptedControl {
        BoundScriptedControl {
            control: control.id,
            owner_window,
            host_window: self.host,
            publication: self.publication,
            kind,
            name: control.name,
            scope: self.scope,
            lifetime: self.lifetime,
            visible,
            eligible: visible,
            open_country: false,
            click: None,
            bound_action: None,
        }
    }
}

pub(super) fn apply_scripted_window(m: &Memory, shield_helper: ShieldHelperId, projection: Projection, eval: &ScriptedWindowTreeEval) -> Result<bool> {
    let host_window = projection.host;
    let mut traversal = Traversal::default();
    traversal.windows.insert(host_window, VisitedWindow { parent: host_window, active: true });
    let mut staged = Vec::new();
    let binding = demand::lookup(host_window).map(|d| d.binding());
    let valid = || demand::lookup(host_window).map(|d| d.binding()) == binding;
    let mut pass = WindowPass {
        widgets: WidgetPass::new(m, &valid),
        m,
        shield_helper,
        projection,
        traversal: &mut traversal,
        staged: &mut staged,
        visuals: DefaultHasher::new(),
    };
    pass.apply_subtree(host_window, eval, 0)?;
    pass.widgets.check()?;
    // Compare what the frame displays independently of the publication's
    // revision. Only the drawing reuse hint uses this digest. Admission and
    // projection always compare full identities and consume the current lease.
    let mut visuals = pass.visuals;
    for bound in &staged {
        (bound.control, bound.kind, bound.visible, bound.eligible).hash(&mut visuals);
    }
    let visuals = visuals.finish();
    let changed;

    // Install the newly projected controls for `host_window` with explicit
    // capacity check (never calling `.clear()` on other live windows), and
    // invalidate hover pins for any control on `host_window` that was removed
    // or rebound to a new lifetime/scope.
    let mut rebound_hovers = Vec::new();
    {
        let mut live = LIVE_CONTROLS.lock().unwrap_or_else(|e| e.into_inner());
        let existing_for_host = live.values().filter(|c| c.host_window == host_window).count();
        let net_total = live.len().saturating_sub(existing_for_host).saturating_add(staged.len());
        if net_total > MAX_BOUND_CONTROLS {
            return Err("bound scripted control table is full".into());
        }
        let mut windows = PROJECTED_WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
        if windows.len() + traversal.windows.keys().filter(|id| !windows.contains_key(id)).count() > MAX_BOUND_CONTROLS {
            return Err("projected window table is full".into());
        }
        changed = windows.get(&host_window).is_none_or(|w| !w.active || w.visuals != visuals);
        for w in windows.values_mut().filter(|w| w.root == host_window) {
            w.active = false;
        }
        for (id, VisitedWindow { parent, active }) in traversal.windows {
            windows.insert(
                id,
                ProjectedWindow {
                    visuals,
                    root: host_window,
                    parent,
                    publication: projection.publication,
                    scope: projection.scope,
                    lifetime: projection.lifetime,
                    active,
                },
            );
        }
        let mut old_for_host = BTreeMap::new();
        live.retain(|&id, bound| {
            if bound.host_window == host_window {
                old_for_host.insert(id, bound.clone());
                false
            } else {
                true
            }
        });
        for item in staged {
            if let Some(prev) = old_for_host.remove(&item.control) {
                if prev.lifetime != item.lifetime || prev.scope != item.scope || prev.name != item.name || prev.kind != item.kind || !item.visible {
                    rebound_hovers.push(item.control);
                }
            }
            let id = item.control;
            if live.insert(id, item).is_some() {
                rebound_hovers.push(id);
            }
        }
        // Any control previously on `host_window` that was skipped (e.g. inside
        // a newly hidden `custom_window` subtree) is also invalidated.
        rebound_hovers.extend(old_for_host.into_keys());
    }
    for ctrl in rebound_hovers {
        crate::host().invalidate_hover_element(ctrl);
    }
    Ok(changed)
}

struct WindowPass<'a> {
    widgets: WidgetPass<'a>,
    visuals: DefaultHasher,
    m: &'a Memory,
    shield_helper: ShieldHelperId,
    projection: Projection,
    traversal: &'a mut Traversal,
    staged: &'a mut Vec<BoundScriptedControl>,
}

impl WindowPass<'_> {
    fn apply_subtree(&mut self, owner: HostWindowId, eval: &ScriptedWindowTreeEval, depth: usize) -> Result<()> {
        let m = self.m;
        let addr = owner.addr();
        let def = m.ptr(addr + WINDOW_DEFINITION)?;
        if def == 0 {
            return Err("scripted host definition disappeared".into());
        }
        let mut buttons = eval.buttons.iter();
        for resolved in BUTTONS.elements(m, addr, def, self.traversal)? {
            let control = resolved?;
            let result = buttons.next().filter(|item| item.name == control.name).ok_or("scripted button changed")?;
            let button = control.id.addr();
            match &result.eval {
                ScriptedButtonEval::MissingDefinition => {}
                ScriptedButtonEval::Hidden => {
                    self.widgets.scripted(button, false)?;
                    self.staged.push(self.projection.control(owner, control, CustomControlKind::Button, false));
                }
                ScriptedButtonEval::Visible { enabled, appearance } => {
                    let kind = match appearance {
                        ScriptedButtonAppearance::Frame(frame) => {
                            frame.hash(&mut self.visuals);
                            CustomControlKind::Button
                        }
                        ScriptedButtonAppearance::Shield { visual, .. } => {
                            visual.hash(&mut self.visuals);
                            CustomControlKind::Shield
                        }
                    };
                    self.apply_button(button, *enabled, appearance)?;
                    let mut bound = self.projection.control(owner, control, kind, true);
                    bound.eligible = *enabled;
                    bound.open_country = matches!(appearance, ScriptedButtonAppearance::Shield { open_country: true, .. });
                    if *enabled {
                        let payload = bound.scope.click_payload(bound.name.clone());
                        bound.bound_action = Some(custom_button_order(payload.clone(), bound.lifetime));
                        bound.click = Some(payload);
                    }
                    self.staged.push(bound);
                }
            }
        }

        let mut text_boxes = eval.text_boxes.iter();
        for resolved in TEXT_BOXES.elements(m, addr, def, self.traversal)? {
            let control = resolved?;
            let result = text_boxes.next().filter(|item| item.name == control.name).ok_or("scripted text box changed")?;
            let textbox = control.id.addr();
            let visible = match &result.eval {
                ScriptedTextBoxEval::MissingDefinition => continue,
                ScriptedTextBoxEval::Hidden => {
                    self.widgets.visible(textbox, false)?;
                    m.write(textbox + TEXTBOX_SCRIPT_HIDDEN, &[1])?;
                    false
                }
                ScriptedTextBoxEval::Visible { text } => {
                    text.hash(&mut self.visuals);
                    m.write(textbox + TEXTBOX_SCRIPT_HIDDEN, &[0])?;
                    self.widgets.visible(textbox, true)?;
                    self.widgets.text(Label(textbox), text.as_bytes())?;
                    true
                }
            };
            self.staged.push(self.projection.control(owner, control, CustomControlKind::TextBox, visible));
        }
        let mut icons = eval.icons.iter();
        for resolved in ICONS.elements(m, addr, def, self.traversal)? {
            let control = resolved?;
            let result = icons.next().filter(|item| item.name == control.name).ok_or("scripted icon changed")?;
            let icon = control.id.addr();
            let visible = match result.eval {
                ScriptedIconEval::MissingDefinition => continue,
                ScriptedIconEval::Hidden => {
                    self.widgets.scripted(icon, false)?;
                    false
                }
                ScriptedIconEval::Visible { frame } => {
                    frame.hash(&mut self.visuals);
                    self.widgets.scripted(icon, true)?;
                    self.widgets.frame(FrameTarget::Icon(Icon(icon)), frame.raw())?;
                    true
                }
            };
            self.staged.push(self.projection.control(owner, control, CustomControlKind::Icon, visible));
        }
        let mut children = eval.children.iter();
        let mut sub_node = m.ptr(def + DEF_SUBWINDOWS_HEAD)?;
        while sub_node != 0 {
            self.traversal.child(depth)?;
            let child = unsafe { call_vslot_2(m, addr, WIN_FIND_SUBWINDOW_SLOT, sub_node, 1)? };
            if child != 0 {
                let child_def = m.ptr(child + WINDOW_DEFINITION)?;
                if child_def != 0 {
                    let name = read_name(m, sub_node)?;
                    let sub = children.next().filter(|item| item.name == name).ok_or("scripted child changed")?;
                    if sub.gate.is_scripted() != (m.u8(child_def + DEF_IS_CUSTOM_WINDOW)? != 0) {
                        return Err("scripted child gate changed".into());
                    }
                    let id = HostWindowId::from_addr(child);
                    (id, sub.gate).hash(&mut self.visuals);
                    self.traversal.windows.insert(id, VisitedWindow { parent: owner, active: sub.gate.subtree_evaluated() });
                    match sub.gate {
                        CustomWindowGate::MissingDefinition => {}
                        CustomWindowGate::HiddenByPotential => {
                            if m.u8(child + GuiWindow::OPEN)? != 0 {
                                self.widgets.window(child, false)?;
                            }
                        }
                        CustomWindowGate::Passing | CustomWindowGate::Unscripted => {
                            if sub.gate == CustomWindowGate::Passing && m.u8(child + GuiWindow::OPEN)? == 0 {
                                self.widgets.window(child, true)?;
                            }
                            self.apply_subtree(id, sub.subtree.as_ref().ok_or("missing scripted subtree")?, depth + 1)?;
                        }
                    }
                }
            }
            sub_node = m.ptr(sub_node + SUBWINDOW_NODE_NEXT)?;
        }
        if buttons.next().is_some() || text_boxes.next().is_some() || icons.next().is_some() || children.next().is_some() {
            return Err("scripted control disappeared".into());
        }
        Ok(())
    }

    fn apply_button(&self, button: usize, trigger: bool, appearance: &ScriptedButtonAppearance) -> Result<()> {
        let m = self.m;
        let shield_helper = self.shield_helper;
        // Passing `potential`: clear prohibition (`+0x300`), show (`+0x88`)
        // *before* writing trigger eligibility (`+0x80`).

        self.widgets.scripted(button, true)?;
        self.widgets.enabled(Button(button), trigger)?;

        match appearance {
            ScriptedButtonAppearance::Frame(frame) => {
                self.widgets.frame(FrameTarget::Button(Button(button)), frame.raw())?;
            }
            ScriptedButtonAppearance::Shield { visual, open_country, .. } => {
                apply_pure_shield_visual(m, button, visual)?;
                if !shield_helper.is_null() {
                    let helper = shield_helper.addr();
                    let emitter = button + BUTTON_SIGNAL_EMITTER;
                    let open_receiver = helper + SHIELD_OPEN_COUNTRY_RECEIVER;
                    let has_open = signal_list_contains(m, button, open_receiver)?;
                    if *open_country && !has_open {
                        unsafe { call_vslot_1(m, emitter, SIGNAL_SUBSCRIBE_SLOT, open_receiver)? };
                    } else if !*open_country && has_open {
                        unsafe { call_vslot_1(m, emitter, SIGNAL_UNSUBSCRIBE_SLOT, open_receiver)? };
                    }
                    let right_receiver = helper + SHIELD_RIGHT_CLICK_RECEIVER;
                    if !signal_list_contains(m, button, right_receiver)? {
                        unsafe {
                            call_vslot_1(m, emitter, SIGNAL_SUBSCRIBE_SLOT, right_receiver)?;
                            call_vslot_1(m, button, CTRL_ALLOW_RIGHT_CLICK_SLOT, 1)?;
                        }
                    }
                }
                // `0x149c1b8..0x149c1ca` re-clears prohibition and re-shows after shield updates.
                self.widgets.scripted(button, true)?;
            }
        }

        Ok(())
    }
}
