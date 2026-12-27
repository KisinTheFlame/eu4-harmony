//! One press follows one published row identity, even when its native button is reused.
use super::*;
#[cfg(test)]
use crate::host::PanelBus as _;
use crate::{
    next_input_serial,
    publication::{AlertAction, InputPayload, OrderedInput},
    TooltipContent,
};
use eu4_harmony_core_domain::outliner::Target;

pub fn bound(binding: BindingLifetime) -> bool {
    DISPLAY.with_borrow(|d| d.list == OWNED.load(Ordering::Acquire) && d.entries.iter().any(|e| e.lifetime == binding))
}

pub fn press(button: usize, right: bool) {
    HELD.set(capture(button, right));
}

pub(crate) fn capture(button: usize, right: bool) -> Option<Held> {
    DISPLAY.with_borrow(|d| {
        if button == 0 || d.list != OWNED.load(Ordering::Acquire) {
            return None;
        }
        let entry = d.entries.iter().find(|e| e.button == button)?;
        let Identity::Item(key) = entry.identity else {
            return None;
        };
        let stamp = panel_bus().capture_press(entry.lifetime)?;
        Some(Held { button, right, key, stamp })
    })
}

fn live<'a>(p: &'a Publication, d: &Display, e: &Entry) -> Option<&'a Row> {
    if d.list != OWNED.load(Ordering::Acquire) || !d.root?.same_context(&p.root()) {
        return None;
    }
    let Identity::Item(key) = e.identity else {
        return None;
    };
    let bucket = p.outliner.as_ref()?.get(key.category);
    bucket.rows.get(e.position).filter(|row| row.key == key && Some(row.left) == e.action)
}

pub(super) fn release(m: &Memory, button: usize, right: bool) {
    if !ordered() {
        return;
    }
    if let Some(held) = HELD.take() {
        release_held(m, button, right, held);
    }
}

pub(crate) fn release_held(m: &Memory, button: usize, right: bool, held: Held) {
    if held.button != button || held.right != right {
        return;
    }
    with_interface_session(
        |p| {
            let Some((row, binding)) = DISPLAY.with_borrow(|d| {
                let entry = d.entries.iter().find(|e| e.button == button)?;
                if entry.identity != Identity::Item(held.key) || !panel_bus().validate_press(held.stamp, entry.lifetime) {
                    return None;
                }
                Some((live(p, d, entry)?, entry.lifetime))
            }) else {
                return;
            };
            let Some(actor) = p.player().actor_country else {
                return;
            };
            if right {
                submit(m, p.root(), actor, row, binding, held);
            } else {
                open(m, row, held.stamp);
            }
        },
        || (),
    );
}

fn submit(m: &Memory, root: PublicationRoot, actor: crate::Tag, row: &Row, binding: BindingLifetime, held: Held) {
    let Some(order) = row.right else {
        return;
    };
    let command = OrderedCommand::Outliner { actor, key: row.key, order };
    if let Some(prompt) = &row.confirmation {
        if let Err(error) = recall::show(m, root, command, prompt) {
            log_once!("drawing: cannot show diplomat recall: {error}");
        }
        return;
    }
    let payload = InputPayload::Command { binding, command };
    let input = OrderedInput::new(next_input_serial(), root.session, root.incarnation, root.viewer_serial, payload).with_press(held.stamp);
    let retry = input.clone();
    if let Err(e) = crate::GuiInputs::submit(
        root,
        input.serial,
        || panel_bus().submit(input),
        move |_, _, _| {
            let valid = with_interface_session(
                |p| {
                    DISPLAY.with_borrow(|d| {
                        d.entries
                            .iter()
                            .find(|e| e.lifetime == binding && e.button == held.button)
                            .and_then(|e| live(p, d, e))
                            .is_some_and(|row| row.key == held.key && row.right == Some(order))
                    })
                },
                || false,
            );
            if !bound(binding) || valid != Some(true) {
                return Err(crate::SubmitRefusal::Expired);
            }
            panel_bus().submit(retry.clone()).map(drop)
        },
    ) {
        log_once!("drawing: outliner command skipped: {e:?}");
    }
}

fn open(m: &Memory, row: &Row, stamp: PressStamp) {
    let idler = gui_idler_addr();
    let action = match row.left {
        Open::Province(id) => AlertAction::SelectProvince(id),
        Open::Center(id) => AlertAction::CenterProvince(id),
        Open::Trade(id) => AlertAction::OpenTradeNode(id),
        Open::Unit(id) => AlertAction::CycleUnits(Box::new([id])),
        Open::Diplomacy(tag) => AlertAction::Diplomacy(tag),
        Open::Page(page) => AlertAction::CountryPage(page),
        Open::Enable(slot) => {
            if let Err(e) = crate::host().enable_alert(m, idler, slot) {
                log_once!("drawing: cannot restore alert: {e}");
            }
            return;
        }
    };
    if let (Target::Diplomat { province, .. }, Open::Diplomacy(_)) = (row.key.target, row.left) {
        crate::host().dispatch_alert(m, idler, stamp, AlertAction::CenterProvince(province));
    }
    crate::host().dispatch_alert(m, idler, stamp, action);
    if let (Target::Envoy { province, .. } | Target::Available { province, .. }, Open::Trade(_)) = (row.key.target, row.left) {
        crate::host().dispatch_alert(m, idler, stamp, AlertAction::CenterProvince(province));
    }
}

pub fn owns_button(hit: usize) -> bool {
    DISPLAY.with_borrow(|d| d.entries.iter().any(|e| e.button == hit))
}

pub fn tooltips(p: &Publication, only: Option<usize>, mut add: impl FnMut(usize, TooltipContent)) {
    DISPLAY.with_borrow(|d| {
        for entry in &d.entries {
            if entry.button == 0 || only.is_some_and(|hit| entry.button != hit) {
                continue;
            }
            if let Some(row) = live(p, d, entry) {
                add(
                    entry.button,
                    TooltipContent {
                        main: row.tooltip.as_bytes().to_vec(),
                        delayed: row.delayed.as_bytes().to_vec(),
                        flags: [0; 4],
                        position: GuiPos::new(0, 0),
                    },
                );
            }
        }
    });
}
