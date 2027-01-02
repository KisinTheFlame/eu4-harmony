//! Loans: the player's loans, as the economy view's loan window lists them,
//! and repaying one with its repay button (docs/game/countries/power-spending.md,
//! "Loans").
use super::commands::{write, Block};
use super::{action, power, thousandths, Country, Fail, GResult, Session, Status};
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::Loan;
#[cfg(test)]
use eu4_harmony_core_native::objects::list;
use eu4_harmony_core_native::points::Point;
use eu4_harmony_remote::loans::args;
use eu4_harmony_remote::{
    choices::{Amount, Choice, Resource},
    loans::PlayerLoan,
    CountryTag, Date,
};

use eu4_harmony_core_world::domain::development::loans::*;

// Shared dependency points are registered by the development domain.
pub fn points() -> Vec<Point> {
    Vec::new()
}

fn read(m: &Memory, country: Country, loan: Loan) -> GResult<PlayerLoan> {
    let lender = loan.lender(m)?;
    let price = price(m, loan)?;
    let cost = vec![Amount::new(Resource::Ducats, price as f64 / 1000.0)];
    let repay = if country.treasury(m)? as i64 >= price {
        Choice::can(cost)
    } else {
        let values = [(c"VAL", format!("{:.2}", price as f64 / 1000.0))];
        Choice::cannot(power::tooltip(m, c"CV_ECONOMY_LOAN_REPAY_CANT_AFFORD_DESC", &values)?, cost)
    };
    Ok(PlayerLoan {
        loan: m.u32(loan.addr() + ID)?,
        lender: lender.normal().then(|| CountryTag(lender.letters())),
        estate: m.u8(loan.addr() + ESTATE)? != 0,
        amount: loan.amount(m)? as f64,
        interest: thousandths(loan.interest(m)?),
        expires: Date(loan.due(m)?),
        repay,
    })
}

/// The player's loans.
pub fn list(Session { m, ctx, .. }: Session) -> GResult<Vec<PlayerLoan>> {
    loans_of(m, ctx.country)?.into_iter().map(|loan| read(m, ctx.country, loan)).collect()
}

/// The pay_loan command in its written form: the country by its tag and the
/// loan by its ID, as the repay button makes it.
fn written(country: [u8; 3], id: u32, kind: u32) -> String {
    write("pay_loan", Block::new().tag("country", country).block("loan", Block::new().word("id", id).word("type", kind)))
}

/// Repays the player's loan with the ID `id`, as its repay button does once
/// the player confirms.
pub fn repay(Session { m, ctx, commands, .. }: Session, args::Repay { loan: id }: args::Repay) -> GResult<()> {
    let Some(loan) = find(m, ctx.country, id)? else {
        return Err(not_found(id));
    };
    let choice = read(m, ctx.country, loan)?.repay;
    action::carry_out(commands, &choice, "repay the loan", || Ok(written(ctx.player.letters(), id, m.u32(loan.addr() + ID_TYPE)?)))
}

fn find(m: &Memory, country: Country, id: u32) -> GResult<Option<Loan>> {
    for loan in loans_of(m, country)? {
        if m.u32(loan.addr() + ID)? == id {
            return Ok(Some(loan));
        }
    }
    Ok(None)
}

/// The refusal of a loan ID that is none of the player's loans.
fn not_found(loan: u32) -> Fail {
    Fail::new(Status::NotFound, format!("the player has no loan {loan}"))
}

crate::catalogue::bind! {
    eu4_harmony_remote::loans: LoanRequest => LoanAnswer;
    List => list;
    Repay => repay;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{
        buffers::{self, Image, Object},
        commands::{record, Refused},
        As, Caller, Fail, Status, Tag,
    };

    #[test]
    fn the_command_names_the_country_and_the_loan() {
        assert_eq!(super::written(*b"FRA", 12, 4713), r#"pay_loan={ country="FRA" loan={ id=12 type=4713 } }"#);
    }

    /// The fee's function: no interest left to pay, written to `out`.
    extern "C" fn no_fee(_: usize, out: usize) -> usize {
        unsafe { *(out as *mut i32) = 0 };
        0
    }

    /// France, with 500 ducats and one loan of 200, its ID 12 of type 4713,
    /// and the session of it whose commands are recorded.
    struct France {
        _image: Image,
        _objects: Vec<Object>,
        session: Session,
    }

    fn france() -> France {
        let image = Image::new();
        image.function(FEE.rva(), no_fee as *const ());
        let fra = Tag(u64::from_le_bytes(*b"FRA\0\0\0\0\0"));
        let loan = Object::new(Loan::DUE + 4).u32(ID_TYPE, 4713).u32(ID, 12).i32(Loan::AMOUNT, 200);
        let node = Object::new(list::REMOVED + 8).points_to(list::ITEM, loan);
        let country = Object::country(fra, Country::LOANS + 8).i32(Country::TREASURY, 500_000).points_to(Country::LOANS + list::HEAD, node);
        let countries = Object::countries(&[&country]);
        let session = buffers::session(image.memory(), 0, fra, country.at(), countries.at(), Caller::Remote(As::Player));
        France { _image: image, _objects: vec![country, countries], session }
    }

    #[test]
    fn repaying_a_loan_posts_the_repay_button_s_command_through_the_session() {
        let france = france();
        repay(france.session, args::Repay { loan: 12 }).unwrap();
        assert_eq!(record::posted(), [r#"pay_loan={ country="FRA" loan={ id=12 type=4713 } }"#]);
        let Err(Fail { status, message }) = repay(france.session, args::Repay { loan: 13 }) else { panic!("loan 13 was repaid") };
        assert_eq!((status, message.as_str()), (Status::NotFound, "the player has no loan 13"));
        // The command's own check is the game's, and gives no reason.
        record::refuse_next(Refused::Check);
        let Err(Fail { status, message }) = repay(france.session, args::Repay { loan: 12 }) else { panic!("the refused command was posted") };
        assert_eq!((status, message.as_str()), (Status::Rejected, "the game's command refuses to repay the loan, and gives no reason"));
        assert!(record::posted().is_empty());
    }
}
