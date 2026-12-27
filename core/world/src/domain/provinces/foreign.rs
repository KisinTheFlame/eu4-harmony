mod tips;

use super::*;
use crate::domain::foreign::OpinionValueExt;
use crate::{
    domain::{self, CheckedCall},
    Country,
};
const ATTITUDE_FRAME: usize = 0x68;
pub(super) const STRIDE: usize = 16;
pub(super) const RECORD: usize = 8;
const FROM: usize = 0x10;
const TO: usize = 0x18;
const PROGRESS: usize = 0x40;
static REFORM: CheckedCall<1> = CheckedCall::direct(0x10d0ed8, "e8 23 49 33 ff", "Current or default government type");
static ATTITUDE: CheckedCall<2> = CheckedCall::direct(0x10cfe13, "e8 e8 73 99 ff", "Attitude toward the player");
static INTEGRATING: CheckedCall<1> = CheckedCall::direct(0x10cfe57, "e8 b4 a8 99 ff", "Integration in progress");
static ANNEXING: CheckedCall<1> = CheckedCall::direct(0x10cfe7b, "e8 90 a7 99 ff", "Annexation in progress");
static INTEGRATION: CheckedCall<1> = CheckedCall::direct(0x10cf96c, "e8 0f ae 99 ff", "Active integration");
static ANNEXATION: CheckedCall<1> = CheckedCall::direct(0x10d1432, "e8 49 92 99 ff", "Active annexation");
static COST: CheckedCall<2> = CheckedCall::direct(0x10cff03, "e8 f8 14 9a ff", "Integration cost");
pub(super) fn points() -> Vec<Point> {
    let mut points = tips::points();
    points.extend([
        REFORM.point(),
        ATTITUDE.point(),
        INTEGRATING.point(),
        ANNEXING.point(),
        INTEGRATION.point(),
        ANNEXATION.point(),
        COST.point(),
        Point::keep(0x10cfe1e, "ff 52 68", "Attitude frame").uses(&[ATTITUDE_FRAME]),
        Point::keep(0x10cf9c4, "48 83 c2 10", "Annexation entry size").uses(&[STRIDE]),
        Point::keep(0x10cfa08, "4c 8b 7a 08", "Annexation record").uses(&[RECORD]),
        Point::keep(0x10cfef6, "41 6b 5d 40 64 49 8b 55 18 49 8b 4d 10", "Integration progress and participants").uses(&[PROGRESS, FROM, TO]),
    ]);
    points
}
pub(super) fn capture(m: &Memory, ctx: &Ctx, owner: Country, page: &mut Page) -> GResult<()> {
    let name = details::country_name(m, page.owner)?;
    page.put(Field::ForeignName, &name)?;
    tips::shield(m, owner, page)?;
    let opinion = domain::foreign::OpinionValue::for_player(m, ctx, owner, page.actor)?;
    let color = if opinion.score > 0 { b"\xa7G+".as_slice() } else { b"\xa7R" };
    page.put(Field::Opinion, [color, opinion.score.to_string().as_bytes()].concat())?;
    page.explain(Field::Opinion, opinion.tooltip.as_bytes())?;
    let reform = REFORM.target().call(m, [owner.addr()])?;
    page.overview.government = domain::governance::government_frame(m, reform)?;
    tips::government(m, owner, reform, page)?;
    if let Some(link) = owner.relations().get(m, page.actor.index() as usize, 32768)? {
        let humans = ctx.world.humans().read(m, 32768)?;
        let human = humans.is_empty() || humans.get(page.owner.index() as usize).is_some_and(|&x| x != 0);
        let attitude = ATTITUDE.target().call(m, [link.addr(), usize::from(human)])?;
        if attitude != 0 {
            page.overview.attitude = Some(m.call(m.vslot(attitude, ATTITUDE_FRAME)?, &[attitude])? as i32);
            let base = if human { ATTITUDE.target().call(m, [link.addr(), 0])? } else { attitude };
            tips::stance(m, base, attitude, &name, page)?;
        }
    }
    integration(m, ctx, owner, page)?;
    super::status::capture(m, ctx, owner, page)
}
fn integration(m: &Memory, ctx: &Ctx, owner: Country, page: &mut Page) -> GResult<()> {
    let Some(link) = ctx.country.relations().get(m, page.owner.index() as usize, 32768)? else { return Ok(()) };
    let integrating = INTEGRATING.target().call(m, [link.addr()])? as u8 != 0;
    let record = if integrating {
        INTEGRATION.target().call(m, [link.addr()])?
    } else if ANNEXING.target().call(m, [link.addr()])? as u8 != 0 {
        ANNEXATION.target().call(m, [link.addr()])?
    } else {
        return Ok(());
    };
    if record != 0 {
        let from = Tag(m.u64(record + FROM)?);
        let to = Tag(m.u64(record + TO)?);
        if from == page.actor && to == page.owner {
            let progress = m.i32(record + PROGRESS)?.wrapping_mul(100);
            let cost = COST.target().call(m, [from.0 as usize, to.0 as usize])? as i32;
            let percent = if cost != 0 {
                progress / cost / 1000
            } else if progress == 0 {
                100
            } else {
                progress / 1000
            };
            page.overview.integration = Some(Integration { integrating, percent });
            let tip = tips::integration(m, owner, record, integrating, page)?;
            super::claim::cancel(m, ctx, page, integrating, tip)?;
        }
    }
    Ok(())
}
