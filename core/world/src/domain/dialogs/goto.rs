//! Resolve map destinations and special windows while the simulation owns the world.
use super::*;
use crate::{
    commands::{self, Block},
    domain::{
        self,
        alerts::TradeNodeId,
        mechanics::{empire, Window},
        ProvinceId,
    },
};

const STOP_IMPROVING: u32 = 0x2f57;
const ACTOR_FIELD: u32 = 0x289d;
const TARGET_FIELD: u32 = 0x6b;
const USES_PAPACY: usize = 0x110;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x83023c, "c7 40 44 57 2f 00 00", "Stop improving relations command").uses(&[STOP_IMPROVING as usize]),
        Point::keep(0x2b14c0, "41 83 f8 6b 74 66 41 81 f8 9d 28 00 00", "Stop improving relations tag fields")
            .uses(&[TARGET_FIELD as usize, ACTOR_FIELD as usize]),
        Point::keep(0x8306ae, "80 b9 10 01 00 00 00 74 25 48 83 b9 78 05 00 00 00", "Religion has a papacy").uses(&[USES_PAPACY]),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Request {
    Building(ProvinceId),
    Merchant { province: ProvinceId, page: Option<u8> },
    Country(u8),
    Empire,
    Papacy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Navigation {
    Camera { select: Option<ProvinceId>, position: finder::Destination },
    Open { trade: Option<TradeNodeId>, page: Option<u8> },
    Window(Window),
    None,
}

pub(super) fn read(m: &Memory, ctx: &World, request: Request) -> GResult<Navigation> {
    let province = |id: ProvinceId| -> GResult<_> {
        let p = crate::province_array(m, ctx.world)?.get(id.get() as usize);
        Ok(p.filter(|p| p.id(m) == Ok(id.get() as i32)))
    };
    match request {
        Request::Building(id) => {
            let Some(p) = province(id)? else { return Ok(Navigation::None) };
            let select = (!p.selected(m)?).then_some(id);
            Ok(finder::position(m, ctx, p)?.map_or(Navigation::None, |position| Navigation::Camera { select, position }))
        }
        Request::Merchant { province: id, page } => {
            let mut trade = None;
            if let Some(p) = province(id)? {
                if domain::visibility(m, p, ctx.player.acting())? != domain::ProvinceVisibility::TerraIncognita {
                    if let Some(node) = p.trade_node(m)? {
                        trade = TradeNodeId::identify(m, ctx.world, node.addr())?;
                    }
                }
            }
            Ok(Navigation::Open { trade, page })
        }
        Request::Country(page) => Ok(Navigation::Open { trade: None, page: Some(page) }),
        Request::Empire => {
            let tag = Tag(m.u64(ctx.world.addr() + empire::HRE + empire::field::EMPEROR)?);
            if tag.normal() {
                let emperor = crate::country(m, ctx, tag)?;
                if emperor.owned_count(m)? != 0 {
                    if let Some(capital) = emperor.capital(m)? {
                        if domain::visibility(m, capital, ctx.player.acting())? != domain::ProvinceVisibility::TerraIncognita {
                            return Ok(Navigation::Window(Window::Empire));
                        }
                    }
                }
            }
            Ok(Navigation::None)
        }
        Request::Papacy => {
            let viewer = crate::country(m, ctx, ctx.player.seen_as())?;
            if let Some(religion) = viewer.state_religion(m)? {
                if m.u8(religion.addr() + USES_PAPACY)? != 0 && religion.papacy(m)? != 0 {
                    return Ok(Navigation::Window(Window::Papacy));
                }
            }
            Ok(Navigation::None)
        }
    }
}

pub(super) fn stop<'m>(m: &'m Memory, ctx: &World, actor: Tag, target: Tag) -> Option<NativeCommand<'m>> {
    if !actor.normal() || !target.normal() || actor == target {
        return None;
    }
    crate::country(m, ctx, actor).ok()?;
    crate::country(m, ctx, target).ok()?;
    let kind = commands::type_name(m, STOP_IMPROVING)?;
    let body = Block::new().tag(&commands::type_name(m, ACTOR_FIELD)?, actor.letters()).tag(&commands::type_name(m, TARGET_FIELD)?, target.letters());
    NativeCommand::from_written(m, &commands::write(&kind, body)).ok()
}
