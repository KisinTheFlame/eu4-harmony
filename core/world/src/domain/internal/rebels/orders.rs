//! Resolve the faction again before constructing a command. Never keep the
//! pointer in the native list row, even for actions displaying a confirmation.
use super::*;
use crate::{
    domain::ProvinceId,
    power::{self, Spending},
};
use eu4_harmony_remote::choices::PowerKind;

pub(super) const ACCEPT_SIZE: usize = 0x120;
pub(super) static ACCEPT: CheckedCall<2> = CheckedCall::direct(0xf96c2b, "e8 20 25 b1 ff", "Construct the command that accepts rebel demands");
pub(super) const CORE: i32 = 17;
pub(super) const CULTURE: i32 = 20;

pub(super) fn points() -> Vec<Point> {
    vec![
        ACCEPT.point(),
        Point::keep(0xf96c12, "b9 20 01 00 00", "Size of the command carrying the rebel scope").uses(&[ACCEPT_SIZE]),
        Point::keep(0xf98198, "48 c7 40 68 11 00 00 00 89 58 70", "Core a rebel province with administrative power").uses(&[CORE as usize]),
        Point::keep(0xf9926e, "c7 43 68 14 00 00 00 c7 43 6c 01 00 00 00", "Change a rebel province's culture with diplomatic power").uses(&[CULTURE as usize]),
        Point::keep(
            0xf98cfc,
            "c7 42 44 cb 28 00 00 48 c7 42 48 ff ff 00 00 4c 89 0a 48 89 42 50 41 8b 40 20 89 42 60 66 c7 42 64 00 01",
            "Send a missionary to the rebel province",
        ),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order {
    pub(super) faction: u64,
    pub(super) seed: u32,
    pub(super) kind: Kind,
    pub(super) province: Option<ProvinceId>,
    pub(super) owner: Tag,
    pub(super) confirmed_amount: i32,
}

impl Order {
    pub fn uses_country_message_dialog(&self) -> bool {
        matches!(self.kind, Kind::HarshTreatment | Kind::ProvokeRevolt)
    }

    pub(in crate::domain::internal) fn build<'m>(&self, m: &'m Memory, world: &World, actor: Tag) -> Option<NativeCommand<'m>> {
        let country = crate::country(m, world, actor).ok()?;
        let ctx = Ctx { player: actor, country, world: world.world, countries: world.countries, date: world.date };
        let f = country.rebel_factions().read(m, 4096).ok()?.into_iter().find(|f| f.id(m).ok() == Some(self.faction))?;
        if f.owner(m).ok()? != actor || f.seed(m).ok()? != self.seed || (f.disbanded(m).ok()? && !f.persistent(m).ok()?) {
            return None;
        }
        let kind = f.r#type(m).ok()??;
        let written = match self.kind {
            Kind::AcceptDemands => {
                if actions::refusal(m, actor, f, kind).ok()?.is_some() {
                    return None;
                }
                let mut scope = actions::faction_scope(m, actor, f).ok()?;
                return NativeCommand::construct(m, ACCEPT_SIZE, |at| ACCEPT.target().call(m, [at, scope.address()])).ok();
            }
            Kind::Stability => {
                if !actions::shows_stability(m, kind).ok()? || !Spending::new(m, power::BOOST_STABILITY, PowerKind::Adm, 0).ok()?.allowed(m, actor).ok()? {
                    return None;
                }
                power::written(actor.letters(), power::BOOST_STABILITY, PowerKind::Adm, 0)
            }
            Kind::HarshTreatment => {
                if expansion::MAY_TREAT_HARSHLY.call(m, [country.addr(), f.addr(), 0, 0]).ok()? as u8 == 0
                    || Spending::new(m, expansion::HARSH_TREATMENT, PowerKind::Mil, 0).ok()?.about_id(self.faction).cost(m, actor).ok()?
                        != self.confirmed_amount
                {
                    return None;
                }
                expansion::harsh_written(actor, self.faction)
            }
            Kind::ProvokeRevolt => {
                if crate::commands::movement::SETTING.call(m, [m.at(expansion::PROVOKE_DLC)]).ok()? as u8 == 0
                    || expansion::MAY_PROVOKE.call(m, [f.addr(), 0]).ok()? as u8 == 0
                    || actions::provoked_size(m, &ctx, f).ok()? != self.confirmed_amount
                {
                    return None;
                }
                let token = |n| crate::commands::type_name(m, n);
                expansion::provoke_written(&token(0x3972)?, &token(0x2aa9)?, &token(0xe6)?, actor, self.faction)
            }
            Kind::BuildCore | Kind::SendMissionary | Kind::ChangeCulture => {
                let id = self.province?;
                let ids = f.provinces().read(m, 4096).ok()?;
                let p = dialog::targets(m, &ctx, f, &ids).ok()?.into_iter().find(|p| p.id(m).ok() == Some(id.get() as i32))?;
                if p.owner(m).ok()? != self.owner || !actions::offered(m, &ctx, f, kind, p, self.kind).ok()? {
                    return None;
                }
                match self.kind {
                    Kind::BuildCore if actions::can_core(m, &ctx, p).ok()? => power::written(actor.letters(), CORE, PowerKind::Adm, id.get() as i32),
                    Kind::SendMissionary if missionaries::MAY_SEND.call(m, [country.addr(), p.addr()]).ok()? as u8 != 0 => {
                        missionaries::written(self.owner, actor, id.get(), false)
                    }
                    Kind::ChangeCulture if actions::can_convert(m, &ctx, p).ok()? => power::written(actor.letters(), CULTURE, PowerKind::Dip, id.get() as i32),
                    _ => return None,
                }
            }
        };
        NativeCommand::from_written(m, &written).ok()
    }
}
