//! The native action list and every pointer into it stay on the simulation
//! thread. Window choices carry the same identity as the confirmation demand.
use super::{localized, CATEGORY};
use crate::domain::dialogs::outgoing::ActionExt;
use crate::{
    commands,
    domain::{
        dialogs::{
            formatting::{native, Values},
            outgoing::{self, Action as DialogAction},
        },
        foreign::{acts, diplomacy::*, text, GameText},
        CheckedCall,
    },
    Ctx, GResult, Tag,
};
pub use eu4_harmony_core_domain::foreign::countries::actions::{Actions, Entry, Group, Outgoing};
use eu4_harmony_core_native::{
    game_heap, game_string,
    layout::{NativeObject, ValVec},
    memory::Memory,
    objects::{campaign::classes, gui::diplomacy_page, DiplomaticAction, Province},
    points::{GameFunction, Point},
};

const TOP_LEVEL: u32 = DiplomaticAction::TYPE_ACTION;
const DECLARE: u32 = 0x293b;
const CTA_WAR: usize = 0x4c;
const MAINTAINED: usize = 0xf8;
const ACTION: usize = 0x140;
const PAGE: usize = 0x58;
const CALLER_OVERLORD: usize = 0x18f0;
const EXPANDED: usize = 0x2468;
const UNLAWFUL_PROVINCE: usize = 0x40;
const ENEMY_NODE_NEXT: usize = 0x10;
const ENEMY_NODE_SIZE: usize = 0x20;
const HOVER: GameFunction<3> = GameFunction::at(0xef21e0);
static CALL_ALLY_ENEMIES: CheckedCall<8> = CheckedCall::direct(0xef2db1, "e8 5a a9 64 ff", "Enemies joined against a pending call to arms");
static OTHER_CBS: CheckedCall<3> = CheckedCall::direct(0xef2e98, "e8 b3 bf ea ff", "Casus belli from subjects");
static DIRECT_CB: CheckedCall<2> = CheckedCall::direct(0xef2ef4, "e8 e7 9b 39 ff", "Casus belli of the sender");
pub(in crate::domain) static UNLAWFUL: CheckedCall<3> = CheckedCall::direct(0xef303d, "e8 0e 56 4c ff", "Provinces considered for unlawful territory");

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(HOVER, "48 89 5c 24 08 48 89 54 24 10 55 56 57 41 54", "Diplomatic action tooltip"),
        Point::keep(0xef2276, "49 8b 8c 24 40 01 00 00", "Diplomatic action on the entry").uses(&[ACTION]),
        Point::keep(0xef29aa, "49 8b 44 24 58 48 8b 80 38 01 00 00", "Target for unlawful territory").uses(&[PAGE, diplomacy_page::TARGET]),
        Point::keep(0xef1eed, "ff 90 f8 00 00 00", "Action keeps a diplomat").uses(&[MAINTAINED]),
        Point::keep(0xef2d4f, "48 8b 80 f0 18 00 00", "Skip pending call-to-arms check for caller's overlord").uses(&[CALLER_OVERLORD]),
        Point::keep(0xef2d8a, "8b 47 4c", "War on a pending call to arms").uses(&[CTA_WAR]),
        Point::keep(0xef2de8, "48 8d 05 59 55 d4 00", "Empty reason sink for pending call-to-arms check").uses(&[classes::POINTER_ARRAY]),
        Point::keep(0xef2e10, "48 8b 7e 10 ba 20 00 00 00", "Enemy tag node layout in pending call-to-arms check").uses(&[ENEMY_NODE_NEXT, ENEMY_NODE_SIZE]),
        Point::keep(0xef3070, "89 4e 40", "Unlawful province on the current action").uses(&[UNLAWFUL_PROVINCE]),
        Point::keep(0xf0c33d, "48 81 c2 68 24 00 00", "Expanded diplomacy categories").uses(&[EXPANDED]),
        Point::keep(0xf0c6f9, "41 81 3c 0e 65 01 00 00", "Actions outside a category").uses(&[TOP_LEVEL as usize]),
        Point::keep(0xf1d741, "81 fd c7 29 00 00 7f 4e 74 45 8b cd 81 e9 2e 28 00 00 74 34 83 e9 01 74 28 81 e9 ae 00 00 00 74 19 83 e9 5c 74 0d 81 f9 8b 00 00 00 75 50 8d 51 93 eb 73 ba 5a 00 00 00 eb 6c ba 0a 00 00 00 eb 65 ba 46 00 00 00 eb 5e ba 32 00 00 00 eb 57 ba 64 00 00 00 eb 50", "First six diplomacy category weights"),
        Point::keep(0xf1d797, "81 fd eb 29 00 00 74 43 81 fd 81 2a 00 00 74 34 81 fd b4 2b 00 00 74 25 81 fd c9 32 00 00 74 16 81 fd 3a 34 00 00 74 07 ba e8 03 00 00 eb 21 ba 50 00 00 00 eb 1a ba 4b 00 00 00 eb 13 ba 28 00 00 00 eb 0c ba 14 00 00 00 eb 05 ba 3c 00 00 00", "Remaining diplomacy category weights"),
        CALL_ALLY_ENEMIES.point(), OTHER_CBS.point(), DIRECT_CB.point(), UNLAWFUL.point(),
    ]
}

// The list's insertion sort compares weights, preserving panel order on ties.
fn weight(token: u32) -> u16 {
    match token {
        0x28dd => 10,
        0x2a81 => 20,
        0x29c4 => 30,
        0x2bb4 => 40,
        0x282e => 50,
        0x29eb => 60,
        0x282f => 70,
        0x32c9 => 75,
        0x343a => 80,
        0x2939 => 90,
        0x29c7 => 100,
        _ => 1000,
    }
}

fn sprite(m: &Memory, token: u32) -> GResult<GameText> {
    let name = commands::type_name(m, token).ok_or_else(|| "unknown diplomatic action sprite".to_string())?;
    text(format!("GFX_diplomacy_action_{name}"))
}

fn has_cb(m: &Memory, ctx: &Ctx, target: Tag) -> GResult<bool> {
    let mut other = [0usize; 3];
    let result = OTHER_CBS.target().call(m, [ctx.player.0 as usize, target.0 as usize, other.as_mut_ptr() as usize]);
    game_heap::free_vector(m, other)?;
    result?;
    if other[0] != other[1] {
        return Ok(true);
    }
    let Some(record) = ctx.country.relations().get(m, target.index() as usize, 32768)? else { return Ok(false) };
    let Some(diplomacy) = record.diplomacy(m)? else { return Ok(false) };
    Ok(DIRECT_CB.target().call(m, [diplomacy.addr(), record.other(m)?.0 as usize])? as u8 != 0)
}

fn accepts(m: &Memory, ctx: &Ctx, target: Tag, a: DiplomaticAction, token: u32) -> GResult<bool> {
    if !matches!(token, CALL_TO_ARMS | UNLAWFUL_TERRITORY) {
        return Ok(m.call(a.vslot(m, DiplomaticAction::ACCEPTS)?, &[a.addr(), 0])? as u8 != 0);
    }
    let mut storage = [0usize; 4];
    let factors = THREAD_BREAKDOWN.call(m, [m.at(BREAKDOWN_KEY), storage.as_mut_ptr() as usize])?;
    let score = || -> GResult<bool> {
        BREAKDOWN_CLEAR.call(m, [factors])?;
        Ok(m.call(a.vslot(m, DiplomaticAction::ACCEPTANCE)?, &[a.addr(), factors, 0])? as i32 >= 1)
    };
    let result = if token == CALL_TO_ARMS {
        m.write(a.addr() + CALL_TO_ARMS_ASKING, &[1])?;
        let value = score();
        m.write(a.addr() + CALL_TO_ARMS_ASKING, &[0])?;
        value
    } else {
        let mut provinces = [0usize; 3];
        let result = (|| {
            let c = crate::country(m, ctx, target)?;
            UNLAWFUL.target().call(m, [c.addr(), provinces.as_mut_ptr() as usize, ctx.country.addr()])?;
            let count = eu4_harmony_core_native::containers::span(provinces[0], provinces[1], 8, 32768)?;
            for i in 0..count {
                let Some(p) = Province::from_addr(m.ptr(provinces[0] + 8 * i)?) else { continue };
                m.write(a.addr() + UNLAWFUL_PROVINCE, &p.id(m)?.to_le_bytes())?;
                if score()? {
                    return Ok(true);
                }
            }
            Ok(false)
        })();
        game_heap::free_vector(m, provinces)?;
        m.write(a.addr() + UNLAWFUL_PROVINCE, &0i32.to_le_bytes())?;
        result
    };
    BREAKDOWN_CLEAR.call(m, [factors])?;
    result
}

fn template(token: u32, offer: bool) -> &'static [u8] {
    if let Some(kind) = outgoing::Form::for_action(token, offer) {
        return kind.template();
    }
    match token {
        0x2dde if !offer => b"DefaultDiplomacyDialog",
        CALL_TO_ARMS => b"CallAllyDialog",
        0x3375 | 0x3bcb | 0x3bcd => b"SubjectInteractionDialog",
        0x3bd3 => b"TradeFavorsForTrustDialog",
        0x2948 => b"GiftDiplomacyDialog",
        0x2947 => b"SendInsultDiplomacyDialog",
        0x39c1 => b"AppointCardinalDiplomacyDialog",
        0x2af1 => b"FabricateClaimDialog",
        0x36b6 => b"FabricateClaimOnStateDialog",
        0x2dde => b"SupportRebelsDiplomacyDialogue",
        0x2dda => b"EnforcePeaceDiplomacyDialogue",
        0x343e => b"InterveneDiplomacyDialogue",
        0x2f0f => b"InviteToFederationDiplomacyDialog",
        _ => b"DefaultDiplomacyDialog",
    }
}

pub(in crate::domain) fn route(m: &Memory, sender: Tag, target: Tag, a: DiplomaticAction, token: u32, caption: &GameText) -> GResult<Outgoing> {
    Ok(match token {
        DECLARE => Outgoing::Declare { sender, target, title: caption.clone() },
        0x293c => Outgoing::Peace { sender, target },
        _ => {
            let action = DialogAction::read(m, a)?;
            Outgoing::Confirm { action, template: template(token, a.offer(m)?) }
        }
    })
}

fn blocked_by_pending_cta(m: &Memory, ctx: &Ctx, target: Tag) -> GResult<bool> {
    for cta in crate::domain::dialogs::offers::incoming(m, ctx.country)? {
        if cta.kind_token(m)? != CALL_TO_ARMS {
            continue;
        }
        let caller = cta.from(m)?;
        let called = cta.to(m)?;
        let Ok(caller_country) = crate::country(m, ctx, caller) else { continue };
        if called.index() == Tag(m.u64(caller_country.addr() + CALLER_OVERLORD)?).index() {
            continue;
        }
        let war_id = m.u32(cta.addr() + CTA_WAR)? as usize;
        let mut list = [0usize; 3];
        let mut sink = [m.at(classes::POINTER_ARRAY), 0, 0];
        let call_result = CALL_ALLY_ENEMIES
            .target()
            .call(m, [caller.0 as usize, called.0 as usize, Tag::NONE.0 as usize, list.as_mut_ptr() as usize, 1, war_id, 1, sink.as_mut_ptr() as usize]);
        let mut matched = false;
        let mut cur = list[0];
        let mut steps = 0usize;
        while cur != 0 && steps < 4096 {
            let next = m.ptr(cur + ENEMY_NODE_NEXT).unwrap_or(0);
            if !matched && m.u64(cur).is_ok_and(|raw| Tag(raw).index() == target.index()) {
                matched = true;
            }
            let _ = game_heap::delete(m, cur, ENEMY_NODE_SIZE);
            cur = next;
            steps += 1;
        }
        if sink[1] != 0 {
            let _ = game_heap::delete(m, sink[1], 0);
        }
        call_result?;
        if matched {
            return Ok(true);
        }
    }
    Ok(false)
}

fn entry(m: &Memory, ctx: &Ctx, target: Tag, a: DiplomaticAction, category: Option<u32>) -> GResult<Entry> {
    let token = a.kind_token(m)?;
    let caption = text(game_string::written(m, |s| m.call(a.vslot(m, outgoing::TITLE)?, &[a.addr(), s]))?.1)?;
    let enabled =
        !(token == DECLARE && blocked_by_pending_cta(m, ctx, target)?) && m.call(a.vslot(m, DiplomaticAction::OFFERED)?, &[a.addr(), 0, 0])? as u8 != 0;
    let allowed = enabled && m.call(a.vslot(m, DiplomaticAction::ALLOWED)?, &[a.addr(), 0, 0])? as u8 != 0;
    let maintained = m.call(a.vslot(m, MAINTAINED)?, &[a.addr()])? as u8 != 0;
    let mut page = Values::<40>::new(m);
    page.put(diplomacy_page::TARGET, &target.0.to_le_bytes())?;
    let mut row = Values::<41>::new(m);
    row.put(PAGE, &page.addr().to_le_bytes())?;
    row.put(ACTION, &a.addr().to_le_bytes())?;
    let mut tip = |name| native(m, HOVER, row.addr(), name);
    let button = tip(c"button_diploaction")?;
    let diplomat = maintained.then(|| tip(c"diplomat")).transpose()?;
    let casus_belli = (token == DECLARE && has_cb(m, ctx, target)?).then(|| tip(c"cb_list_icon")).transpose()?;
    let acceptance =
        if !acts::NO_ACCEPTANCE.contains(&token) && a.needs_answer(m)? { Some((accepts(m, ctx, target, a, token)?, tip(c"ai_accept")?)) } else { None };
    let outgoing = route(m, ctx.player, target, a, token, &caption)?;
    Ok(Entry {
        category,
        caption,
        sprite: if category.is_none() { sprite(m, token)? } else { GameText::empty() },
        enabled,
        allowed,
        button,
        diplomat,
        casus_belli,
        acceptance,
        outgoing,
    })
}

pub(super) fn read(m: &Memory, ctx: &Ctx, target: Tag) -> GResult<Actions> {
    let expanded = ValVec::<u32>::from_addr(ctx.world.addr() + EXPANDED).ok_or_else(|| "missing diplomacy categories".to_string())?.read(m, 4096)?;
    let panel = Panel::list(m, ctx, target)?;
    let mut groups = Vec::<Group>::new();
    let mut entries = Vec::with_capacity(panel.actions.len());
    for &a in &panel.actions {
        let token = m.call(a.vslot(m, CATEGORY)?, &[a.addr()])? as u32;
        let category = (token != TOP_LEVEL).then_some(token);
        if category.is_some() && !groups.iter().any(|g| g.token == token) {
            let name = commands::type_name(m, token).ok_or_else(|| "unknown diplomatic action category".to_string())?;
            groups.push(Group {
                token,
                caption: localized(m, format!("DIPLOMACYACTION_CATEGORY_{name}").into_bytes())?,
                sprite: sprite(m, token)?,
                expanded: expanded.contains(&token),
            });
        }
        entries.push(entry(m, ctx, target, a, category)?);
    }
    groups.sort_by_key(|g| weight(g.token));
    Ok(Actions { groups: groups.into_boxed_slice(), entries: entries.into_boxed_slice() })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_panel_token_binds_both_directions() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        extern "C" fn kind(at: usize) -> usize {
            // SAFETY: The test stores the token in the second word.
            unsafe { *((at as *const usize).add(1)) }
        }
        extern "C" fn name(_: usize, out: usize) -> usize {
            unsafe { game_string::set_inline(out as *mut u8, b"scripted") };
            out
        }
        extern "C" fn destroy(_: usize) -> usize {
            0
        }
        let image = Image::new();
        image.function(game_string::DESTROY_AT.rva(), destroy as *const ());
        let table = Object::new(0x100).u64(DiplomaticAction::KIND, kind as *const () as u64).u64(DiplomaticAction::NAME, name as *const () as u64);
        for &token in acts::ALL {
            for offer in [false, true] {
                let object = Object::new(0x60).u64(0, table.at() as u64).u32(8, token).u64(0x10, 1).u64(0x20, 2).u8(0x38, u8::from(offer));
                let a = DiplomaticAction::from_addr(object.at()).unwrap();
                let outgoing = route(image.memory(), Tag(1), Tag(2), a, token, &GameText::empty()).unwrap();
                match outgoing {
                    Outgoing::Peace { .. } => assert_eq!(token, 0x293c),
                    Outgoing::Declare { .. } => assert_eq!(token, DECLARE),
                    Outgoing::Confirm { action, template } => {
                        assert!(!template.is_empty());
                        assert!(!matches!(token, 0x293c | DECLARE));
                        if token == acts::SCRIPTED {
                            assert_eq!(template, b"DefaultDiplomacyDialog");
                            assert_eq!(action.variable_bytes(), 8);
                        }
                        let needs_form = matches!(token, 0x3028 | 0x3323 | 0x33c8 | 0x2e0b | 0x3307 | 0x3bcc | 0x2a24 | 0x2a29 | 0x3866)
                            || offer && matches!(token, 0x2a25 | 0x2e09 | 0x33b9);
                        assert_eq!(matches!(action.detail, outgoing::Detail::Form(_)), needs_form, "{token:#x} {offer}");
                        if needs_form {
                            assert_ne!(template, b"DefaultDiplomacyDialog");
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn categories_use_native_weights_and_preserve_other_groups() {
        let mut groups = [0x343a, 0x282f, 1, 0x2bb4, 0x282e, 0x28dd, 0x29c4, 0x2a81, 0x29eb, 0x32c9, 0];
        groups.sort_by_key(|&token| weight(token));
        assert_eq!(groups, [0x28dd, 0x2a81, 0x29c4, 0x2bb4, 0x282e, 0x29eb, 0x282f, 0x32c9, 0x343a, 1, 0]);
    }
}
