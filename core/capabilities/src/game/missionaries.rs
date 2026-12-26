//! Missionaries: what the province view's missionary button offers the
//! player in a province, sending and recalling one through the game's own
//! command, and the number of missionaries the game sends by itself
//! (docs/game/diplomacy/envoys.md, "Missionaries").
use super::commands::{write, Block};
use super::{
    action,
    envoys::{self, Kind},
    with_state, Ctx, GResult, Session, Tag,
};
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::Province as NativeProvince;
use eu4_harmony_remote::missionaries::args;
use eu4_harmony_remote::{
    choices::{Amount, Choice, Resource},
    missionaries::{AutomaticMissionaries, MissionaryOptions},
    ProvinceId,
};

use eu4_harmony_core_world::domain::internal::missionaries::*;
pub use eu4_harmony_core_world::domain::internal::missionaries_points as points;


struct Province {
    handle: NativeProvince,
    owner: Tag,
}

fn province(m: &Memory, ctx: &Ctx, id: u32) -> GResult<Province> {
    if id == 0 {
        return Err(eu4_harmony_remote::checks::provinces::not_found(0).into());
    }
    let address = with_state(|s| s.geography.province_address(m, ctx, id))?;
    let handle = NativeProvince::from_addr(address).ok_or_else(|| eu4_harmony_remote::checks::provinces::not_found(id))?;
    Ok(Province { handle, owner: handle.owner(m)? })
}

/// What the province view offers the player in province `id`; in the
/// player's view another's missionary's progress in another country's
/// province is left out, and an undiscovered province is refused as terra
/// incognita, as `province.get` does.
pub fn options(session: Session, args::Options { province: ProvinceId(id) }: args::Options) -> GResult<MissionaryOptions> {
    let Session { m, ctx, .. } = session;
    let address = session.readable_province(id)?;
    let handle = NativeProvince::from_addr(address).ok_or_else(|| eu4_harmony_remote::checks::provinces::not_found(id))?;
    let p = Province { handle, owner: handle.owner(m)? };
    let (working, progress, send, recall) = read(m, &ctx, &p)?;
    let owner = Some(p.owner).filter(|t| t.valid());
    let progress = progress.filter(|_| working || session.sees_inside(owner));
    Ok(MissionaryOptions { province: ProvinceId(id), working, progress, send, recall })
}

/// Whether the player's missionary works there, the conversion's progress,
/// and the send and recall choices.
fn read(m: &Memory, ctx: &Ctx, p: &Province) -> GResult<(bool, Option<f64>, Choice, Choice)> {
    let construction = CONSTRUCTION.call(m, [p.handle.addr()])?;
    let working = construction != 0 && m.u64(construction + SENDER)? == ctx.player.0;
    let progress = (construction != 0).then(|| p.handle.missionary_progress(m).map(|v| v as f64 / 1000.0)).transpose()?;
    let (_, text) = game_string::written(m, |out| WHY_NOT.call(m, [ctx.country.addr(), out, p.handle.addr()]))?;
    let reasons = envoys::lines(&text);
    let may = MAY_SEND.call(m, [ctx.country.addr(), p.handle.addr()])? as u8 != 0;
    let cost = vec![Amount::new(Resource::Missionary, 1.0), Amount::new(Resource::MonthlyDucats, monthly_upkeep(m, ctx, p.handle)?)];
    let send = if construction == 0 && may && reasons.is_empty() { Choice::can(cost) } else { Choice::cannot(reasons, cost) };
    let recall = if working { Choice::can(Vec::new()) } else { Choice::cannot(Vec::new(), Vec::new()) };
    Ok((working, progress, send, recall))
}

/// The upkeep a month of a missionary the player sends to the province, in
/// ducats, as the send missionary tooltip shows it.
fn monthly_upkeep(m: &Memory, ctx: &Ctx, province: NativeProvince) -> GResult<f64> {
    let mut yearly = 0i32;
    UPKEEP.call(m, [ctx.country.addr(), &mut yearly as *mut i32 as usize, province.addr()])?;
    let factor = ctx.country.read_at::<i32>(m, UPKEEP_FACTOR)? as i64;
    Ok((yearly as i64 * factor / 1000) as f64 / 1000.0 / 12.0)
}


/// Sends one of the player's missionaries to province `id`.
pub fn send(Session { m, ctx, commands, .. }: Session, args::Send { province: ProvinceId(id) }: args::Send) -> GResult<()> {
    let p = province(m, &ctx, id)?;
    let (_, _, send, _) = read(m, &ctx, &p)?;
    if !send.can {
        return Err(action::not_allowed("send a missionary there", &send.reasons));
    }
    action::post(commands, &written(p.owner, ctx.player, id, false), "send a missionary there")
}

/// Recalls the player's missionary from province `id`.
pub fn recall(Session { m, ctx, commands, .. }: Session, args::Recall { province: ProvinceId(id) }: args::Recall) -> GResult<()> {
    let p = province(m, &ctx, id)?;
    if !read(m, &ctx, &p)?.0 {
        return Err(envoys::checks::none_there("missionary"));
    }
    action::post(commands, &written(p.owner, ctx.player, id, true), "recall the missionary")
}

/// The player's missionaries and how many of them the game sends by itself.
pub fn automatic(Session { m, ctx, .. }: Session) -> GResult<AutomaticMissionaries> {
    let missionaries = envoys::count(m, ctx.country, Kind::Missionary)?.total;
    let automatic = ctx.country.read_at::<i32>(m, AUTOMATIC)?.max(0) as u32;
    let choice = |can: bool| if can { Choice::can(Vec::new()) } else { Choice::cannot(Vec::new(), Vec::new()) };
    Ok(AutomaticMissionaries { missionaries, automatic, raise: choice(automatic < missionaries), lower: choice(automatic > 0) })
}

/// Has the game send one more (`raise`) or one fewer of the player's
/// missionaries by itself, as the religion view's buttons do.
pub fn set_automatic(session: Session, raise: bool) -> GResult<()> {
    let now = automatic(session)?;
    if raise && now.automatic >= now.missionaries {
        return Err(envoys::checks::all_automatic(now.missionaries));
    }
    if !raise && now.automatic == 0 {
        return Err(envoys::checks::none_automatic());
    }
    let automate = Block::new().tag("country", session.ctx.player.letters());
    let text = write("automate_missionary_command", if raise { automate.word("value", "yes") } else { automate });
    action::post(session.commands, &text, if raise { "have the game send one more missionary" } else { "have the game send one fewer missionary" })
}

crate::catalogue::bind! {
    eu4_harmony_remote::missionaries: MissionaryRequest => MissionaryAnswer;
    Options => options;
    Send => send;
    Recall => recall;
    Automatic => automatic;
    RaiseAutomatic {} => session set_automatic(true);
    LowerAutomatic {} => session set_automatic(false);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::As;

    #[test]
    fn the_command_names_the_owner_the_sender_and_the_province() {
        let (fra, eng) = (Tag(u64::from_le_bytes(*b"FRA\0\0\0\0\0")), Tag(u64::from_le_bytes(*b"ENG\0\0\0\0\0")));
        assert_eq!(written(eng, fra, 236, false), r#"send_missionary={ country="ENG" owned_by="FRA" location=236 }"#);
        assert_eq!(written(eng, fra, 236, true), r#"send_missionary={ country="ENG" owned_by="FRA" location=236 cancel=yes }"#);
    }

    use crate::game::{
        buffers::{self, no, write_inline, yes, Image, Object, Provinces},
        commands::record,
        envoys::POOLS,
        Caller, Fail, Status,
    };

    /// A province of the test's: its missionary construction, and whether
    /// the game's tooltip says the player may not send one there; read by
    /// the game's functions below, in bytes the province leaves unused.
    const BUILDING: usize = 0x10;
    const BARRED: usize = 0x18;

    extern "C" fn construction(province: usize) -> usize {
        unsafe { *((province + BUILDING) as *const usize) }
    }

    extern "C" fn why_not(_: usize, out: usize, province: usize) -> usize {
        if unsafe { *((province + BARRED) as *const u8) } != 0 {
            write_inline(out, "- not heretic");
        }
        0
    }

    /// France, with two missionaries of which the game sends `automatic` by
    /// itself, in a world of English provinces 1 to 3: France's missionary
    /// works in 2, the tooltip bars 3.
    struct France {
        _image: Image,
        _provinces: Provinces,
        _objects: Vec<Object>,
        session: Session,
    }

    fn france(automatic: i32) -> France {
        let image = Image::new();
        image
            .function(CONSTRUCTION.rva(), construction as *const ())
            .function(WHY_NOT.rva(), why_not as *const ())
            .function(MAY_SEND.rva(), yes as *const ())
            .function(UPKEEP.rva(), no as *const ())
            .function(game_string::DESTROY_AT.rva(), no as *const ());
        let (fra, eng) = (Tag(u64::from_le_bytes(*b"FRA\0\0\0\0\0")), Tag(u64::from_le_bytes(*b"ENG\0\0\0\0\0")));
        let provinces = Provinces::new(&image, 4);
        for id in 1..4 {
            provinces.u64(id, NativeProvince::OWNER, eng.0);
        }
        let missionary = Object::new(SENDER + 8).u64(SENDER, fra.0);
        provinces.u64(2, BUILDING, missionary.at() as u64).u8(3, BARRED, 1);
        let france = Object::country(fra, AUTOMATIC + 4)
            .points_to(POOLS, buffers::envoys(vec![(Kind::Missionary, vec![buffers::envoy(true, 0), buffers::envoy(false, 0)])]))
            .i32(AUTOMATIC, automatic);
        let countries = Object::countries(&[&france]);
        let session = buffers::session(image.memory(), provinces.world(), fra, france.at(), countries.at(), Caller::Remote(As::Player));
        France { _image: image, _provinces: provinces, _objects: vec![missionary, france, countries], session }
    }

    fn refused(result: GResult<()>) -> (Status, String) {
        let Err(Fail { status, message }) = result else { panic!("the missionary went") };
        (status, message)
    }

    #[test]
    fn a_missionary_is_sent_and_recalled_by_the_province_view_s_command() {
        let france = france(0);
        send(france.session, args::Send { province: ProvinceId(1) }).unwrap();
        recall(france.session, args::Recall { province: ProvinceId(2) }).unwrap();
        assert_eq!(
            record::posted(),
            [r#"send_missionary={ country="ENG" owned_by="FRA" location=1 }"#, r#"send_missionary={ country="ENG" owned_by="FRA" location=2 cancel=yes }"#]
        );
    }

    #[test]
    fn a_missionary_the_province_view_does_not_offer_is_refused() {
        let france = france(0);
        assert_eq!(refused(send(france.session, args::Send { province: ProvinceId(3) })), (Status::Rejected, "not heretic".into()));
        // One works in 2 already.
        assert_eq!(refused(send(france.session, args::Send { province: ProvinceId(2) })).0, Status::Rejected);
        assert_eq!(refused(recall(france.session, args::Recall { province: ProvinceId(1) })), (Status::Rejected, "the player has no missionary there".into()));
        assert_eq!(refused(send(france.session, args::Send { province: ProvinceId(0) })).0, Status::NotFound);
        assert_eq!(refused(send(france.session, args::Send { province: ProvinceId(4) })).0, Status::NotFound);
        assert!(record::posted().is_empty());
    }

    #[test]
    fn the_game_sends_one_more_or_one_fewer_missionary_within_the_player_s() {
        set_automatic(france(1).session, true).unwrap();
        set_automatic(france(1).session, false).unwrap();
        assert_eq!(record::posted(), [r#"automate_missionary_command={ country="FRA" value=yes }"#, r#"automate_missionary_command={ country="FRA" }"#]);
        let rejected = |why: &str| (Status::Rejected, why.to_string());
        assert_eq!(refused(set_automatic(france(2).session, true)), rejected("the game already sends all of the player's 2 missionaries by itself"));
        assert_eq!(refused(set_automatic(france(0).session, false)), rejected("the game sends none of the player's missionaries by itself"));
        assert!(record::posted().is_empty());
    }

    #[test]
    fn options_refuses_undiscovered_provinces_in_player_view() {
        let france = france(0);
        let discovered = Object::new(16);
        france._provinces.u8(1, NativeProvince::FOGGED, NativeProvince::UNDISCOVERED_BIT).u64(1, NativeProvince::DISCOVERED_BY, discovered.at() as u64);

        assert!(options(france.session, args::Options { province: ProvinceId(1) }).is_ok());
        let err = options(france.session.with_view(crate::game::View::Player), args::Options { province: ProvinceId(1) }).unwrap_err();
        assert_eq!(err.status, Status::NotFound);
        assert!(err.message.contains("discovered"), "{}", err.message);
        drop(discovered);
    }
}
