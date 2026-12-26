//! Both minimized icons and open windows retain the loan identity. The
//! native done flag retires both routes as soon as the order is admitted.
use super::*;
use crate::drawing::{actions::ApplyOutcome, publication::OrderedCommand};
use eu4_harmony_core_native::{hooked_memory, objects::MessageIcon};
use eu4_harmony_core_world::{
    domain::dialogs::{LoanAction, LoanKey, LoanState},
    Tag,
};
use panels::local_actions::{self, PublishedLocalAction};

pub(in crate::drawing) const BANK: usize = 0x1d65500;
pub(in crate::drawing) const COUNTRY: usize = 0x1d65590;
pub(in crate::drawing) const POINTER: usize = 0x238;
pub(in crate::drawing) const ID: usize = 0x240;
pub(in crate::drawing) const BORROWER: usize = 0x248;
pub(in crate::drawing) const EXPIRY: usize = 0x250;
static LOANS: PageDemands<()> = PageDemands::new();
struct Binding {
    root: PublicationRoot,
    host: HostWindowId,
    window: GuiDialog,
    key: LoanKey,
    action: LoanAction,
    _action: PublishedLocalAction,
}
type Buttons = BTreeMap<DisplayedObjectId, Binding>;
thread_local! {
    static BUTTONS: RefCell<Buttons> = const { RefCell::new(BTreeMap::new()) };
}
pub(super) fn reset() {
    LOANS.reset();
    BUTTONS.take();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Pending,
    Close,
    Expired(LoanAction),
    Ready { affordable: bool },
}
impl State {
    fn resolve(row: Option<&LoanState>, decline: LoanAction) -> Self {
        match row {
            None => Self::Pending,
            Some(r) if !r.exists => Self::Close,
            Some(r) if r.expired => Self::Expired(decline),
            Some(r) => Self::Ready { affordable: r.affordable },
        }
    }
    fn enabled(self, action: LoanAction) -> bool {
        matches!(self, Self::Ready { affordable } if affordable || action != LoanAction::Repay)
    }
}
fn identify(m: &Memory, window: GuiDialog) -> Result<Option<(LoanKey, LoanAction)>> {
    let at = window.addr();
    let decline = match m.ptr(at)?.wrapping_sub(m.base) {
        BANK => LoanAction::ExtendBank,
        COUNTRY => LoanAction::RefuseCountry,
        _ => return Ok(None),
    };
    let key = LoanKey { loan_id: m.u64(at + ID)?, borrower: Tag(m.u64(at + BORROWER)?), expiry_date: m.i32(at + EXPIRY)? };
    Ok(Some((key, decline)))
}

fn finish(m: &Memory, window: GuiDialog, icon: Option<MessageIcon>, order: Option<LoanAction>, send: impl FnOnce(LoanAction) -> Result<()>) -> Result<()> {
    if !window.done(m)? {
        if let Some(action) = order {
            send(action)?;
        }
        window.set_done(m, true)?;
    }
    if let Some(icon) = icon {
        icon.set_done(m, true)?;
    }
    Ok(())
}
fn submit(root: PublicationRoot, key: LoanKey, action: LoanAction) -> Result<()> {
    if root.viewer.acting_country() != Some(key.borrower) {
        return Err("borrower changed".into());
    }
    let command = DomainCommand::Dialogs(Command::Loan { loan_id: key.loan_id, action });
    panels::map_prompts::submit(root, [OrderedCommand::Domain { actor: Some(key.borrower), command }])
        .map(drop)
        .map_err(|e| format!("loan order refused: {e:?}"))
}
fn answer(m: &Memory, window: GuiDialog, key: LoanKey, action: LoanAction) -> Result<ApplyOutcome> {
    let Some(root) = panels::ordered_root() else { return Ok(ApplyOutcome::Handled) };
    if window.done(m)? || root.viewer.acting_country() != Some(key.borrower) {
        return Ok(ApplyOutcome::Handled);
    }
    let Some((current, decline)) = identify(m, window)? else { return Ok(ApplyOutcome::Handled) };
    if key != current || (action != LoanAction::Repay && action != decline) {
        return Ok(ApplyOutcome::Handled);
    }
    finish(m, window, None, Some(action), |a| submit(root, key, a))?;
    panels::scene_changed();
    Ok(ApplyOutcome::Rebuild)
}

pub(super) fn project(m: &Memory, idler: InGameIdler, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> Result<()> {
    let root = lease.root();
    let mut windows = Vec::new();
    let mut collect = |window: GuiDialog, icon: Option<MessageIcon>| -> Result<()> {
        if let Some((key, decline)) = identify(m, window)? {
            if window.done(m)? {
                if let Some(icon) = icon {
                    icon.set_done(m, true)?;
                }
            } else {
                windows.push((window, icon, key, decline));
            }
        }
        Ok(())
    };
    if let Some(holder) = idler.message_icon_holder(m)? {
        for icon in holder.icons().read(m, 1024)? {
            if !icon.done(m)? {
                if let Some(window) = icon.dialog(m)? {
                    collect(window, Some(icon))?;
                }
            }
        }
    }
    for window in super::open_popup_dialogs(m, idler)? {
        collect(window, None)?;
    }
    if windows.is_empty() {
        LOANS.remove(&());
        BUTTONS.take();
        return Ok(());
    }
    let mut keys: Vec<_> = windows.iter().map(|w| w.2).collect();
    keys.sort_unstable();
    keys.dedup();
    LOANS
        .request((), root, DemandKey::new(DemandScope::Viewer, PureOperation::Dialogs(Query::Loans(keys.clone().into_boxed_slice()))))
        .map_err(|e| format!("loan demand: {e:?}"))?;
    let rows = match LOANS.read(&(), lease) {
        Some(ResolvedDemand::Dialogs(data)) => match data.as_ref() {
            Snapshot::Loans(rows) => Some(rows),
            _ => None,
        },
        _ => None,
    };
    let mut old = BUTTONS.take();
    let mut next = Buttons::new();
    for (window, icon, key, decline) in windows {
        if !valid() {
            break;
        }
        let state = if root.viewer.acting_country() != Some(key.borrower) {
            State::Close
        } else {
            // An icon and a window may share a loan. Match the deadline too.
            let row = rows.and_then(|r| r.get(keys.binary_search(&key).ok()?)).filter(|s| s.loan_id == key.loan_id);
            State::resolve(row, decline)
        };
        if matches!(state, State::Expired(_) | State::Close) {
            let order = if let State::Expired(action) = state { Some(action) } else { None };
            finish(m, window, icon, order, |a| submit(root, key, a))?;
            continue;
        }
        if icon.is_some() || window.done(m)? {
            continue;
        }
        let Some(gui) = window.window(m)? else { continue };
        if gui.dead(m)? {
            continue;
        }
        let host = HostWindowId::from_addr(gui.addr());
        let current = || valid() && window.window(m) == Ok(Some(gui)) && gui.dead(m) == Ok(false);
        let pass = WidgetPass::new(m, &current);
        for (name, action) in [(c"AgreeButton", LoanAction::Repay), (c"DeclineButton", decline)] {
            let Some(button) = pass.button(gui.addr(), name)? else { continue };
            let enabled = state.enabled(action);
            pass.enabled(button, enabled)?;
            if !enabled {
                continue;
            }
            let id = DisplayedObjectId::from_addr(button.0);
            let binding = if let Some(b) = old.remove(&id).filter(|b| {
                b.host == host
                    && b.window == window
                    && b.key == key
                    && b.action == action
                    && b.root.same_context(&root)
                    && panels::actions::published(id).is_some()
            }) {
                b
            } else {
                let receiver = local_actions::register(host, id, move |m, current| {
                    if !active()
                        || current.addr() != idler.addr()
                        || !panels::ordered_root().is_some_and(|r| r.same_context(&root))
                        || !super::open_popup_dialogs(m, idler)?.contains(&window)
                        || window.window(m)? != Some(gui)
                        || gui.dead(m)?
                    {
                        return Ok(ApplyOutcome::Handled);
                    }
                    answer(m, window, key, action)
                })
                .ok_or("loan receiver capacity")?;
                Binding { root, host, window, key, action, _action: receiver }
            };
            next.insert(id, binding);
        }
        pass.check()?;
    }
    if valid() {
        BUTTONS.set(next);
    }
    Ok(())
}

macro_rules! validity {
    ($name:ident) => {
        replace_hook! {
            $name(ctx) => {
                if !active() {
                    return Replace::Original;
                }
                ctx.rax = usize::from(hooked_memory().u8(ctx.rcx + GuiDialog::DONE) == Ok(0));
                Replace::Return
            }
        }
    };
}
validity!(BANK_VALID);
validity!(COUNTRY_VALID);
fn shortcut(at: usize, action: LoanAction) -> Result<()> {
    let m = hooked_memory();
    if let Some(window) = GuiDialog::from_addr(at) {
        if let Some((key, _)) = identify(&m, window)? {
            answer(&m, window, key, action)?;
        }
    }
    Ok(())
}
macro_rules! method {
    ($name:ident,$action:ident) => {
        replace_hook! {
            $name(ctx) => {
                if !active() {
                    return Replace::Original;
                }
                if let Err(e) = shortcut(ctx.rcx, LoanAction::$action) {
                    log_once!("drawing: loan shortcut refused: {e}");
                }
                ctx.rax = 0;
                Replace::Return
            }
        }
    };
}
method!(REPAY, Repay);
method!(EXTEND, ExtendBank);
method!(REFUSE, RefuseCountry);

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::keep(0x11bc6f1, "4c 89 be 38 02 00 00", "Cached loan pointer").uses(&[POINTER]),
        Point::keep(0x11bc6e7, "48 8d 05 12 8e ba 00 48 89 06", "Bank repayment table").uses(&[BANK]),
        Point::keep(0x11bce78, "48 8d 05 11 87 ba 00 48 89 07", "Country repayment table").uses(&[COUNTRY]),
        Point::keep(0x11bc70b, "48 89 86 40 02 00 00 48 89 9e 48 02 00 00 48 8d 8e 50 02 00 00", "Repayment identity and deadline")
            .uses(&[ID, BORROWER, EXPIRY]),
        Point::replace_hook(0x11bcca0, "48 89 5c 24 08 57 48 83 ec 20", "Bank loan validity", &BANK_VALID),
        Point::replace_hook(0x11bd1c0, "48 89 5c 24 08 57 48 83 ec 20", "Country loan validity", &COUNTRY_VALID),
        Point::replace_hook(0x11bca90, "40 53 48 83 ec 20", "Repay loan", &REPAY),
        Point::replace_hook(0x11bcb00, "40 53 48 83 ec 20", "Extend bank loan", &EXTEND),
        Point::replace_hook(0x11bd100, "40 53 48 83 ec 20", "Refuse country loan", &REFUSE),
    ];
    for (table, decline, valid) in [(BANK, 0x11bcb00, 0x11bcca0), (COUNTRY, 0x11bd100, 0x11bd1c0)] {
        points.extend([
            Point::method(table, 0, 0x11bca40, "Release repayment window"),
            Point::method(table, GuiDialog::ACCEPT, 0x11bca90, "Agree to repay"),
            Point::method(table, GuiDialog::DECLINE, decline, "Decline repayment"),
            Point::method(table, GuiDialog::VALID, valid, "Check repayment"),
        ]);
    }
    points
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn button_and_shortcut_share_one_order_and_close_immediately() {
        let _guard = panels::test_publication_lock();
        let bus = panels::world_executor();
        let borrower = Tag(0x0100_0001_0041_5246);
        bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(borrower)).unwrap();
        let m = Memory { base: 0 };
        let mut bytes = [0u8; 0x258];
        let at = bytes.as_mut_ptr() as usize;
        let window = GuiDialog::from_addr(at).unwrap();
        m.write(at, &BANK.to_le_bytes()).unwrap();
        m.write(at + BORROWER, &borrower.0.to_le_bytes()).unwrap();
        m.write(at + ID, &5u64.to_le_bytes()).unwrap();
        let (key, decline) = identify(&m, window).unwrap().unwrap();
        let stale = LoanKey { loan_id: 4, ..key };
        assert_eq!(answer(&m, window, stale, decline), Ok(ApplyOutcome::Handled));
        assert!(!window.done(&m).unwrap());
        assert_eq!(answer(&m, window, key, LoanAction::Repay), Ok(ApplyOutcome::Rebuild));
        assert!(window.done(&m).unwrap());
        assert_eq!(answer(&m, window, key, decline), Ok(ApplyOutcome::Handled));
        assert_eq!(bus.metrics().pending_ordered_inputs, 1);
    }
    #[test]
    fn pending_and_unaffordable_orders_are_disabled() {
        let decline = LoanAction::ExtendBank;
        let mut row = LoanState { loan_id: 5, exists: true, affordable: false, expired: false };
        assert!(!State::resolve(None, decline).enabled(decline));
        let state = State::resolve(Some(&row), decline);
        assert!(state.enabled(decline));
        assert!(!state.enabled(LoanAction::Repay));
        row.affordable = true;
        assert!(State::resolve(Some(&row), decline).enabled(LoanAction::Repay));
    }
    #[test]
    fn clicks_expiry_and_missing_loans_retire_only_once() {
        let m = Memory { base: 0 };
        for order in [None, Some(LoanAction::Repay), Some(LoanAction::ExtendBank), Some(LoanAction::RefuseCountry)] {
            let mut bytes = [0u8; 0x258];
            let window = GuiDialog::from_addr(bytes.as_mut_ptr() as usize).unwrap();
            let row = LoanState { loan_id: 5, exists: order.is_some(), affordable: true, expired: matches!(order, Some(a) if a != LoanAction::Repay) };
            let state = State::resolve(Some(&row), order.unwrap_or(LoanAction::ExtendBank));
            let decision = match state {
                State::Close => None,
                State::Expired(a) => Some(a),
                State::Ready { .. } => Some(LoanAction::Repay),
                State::Pending => unreachable!(),
            };
            let mut sent = Vec::new();
            for _ in 0..2 {
                finish(&m, window, None, decision, |a| {
                    sent.push(a);
                    Ok(())
                })
                .unwrap();
                assert!(window.done(&m).unwrap());
            }
            assert_eq!(sent, order.into_iter().collect::<Vec<_>>());
        }
    }
}
