//! Format loan terms while the lender and the current rules are available.
use super::*;
use crate::drawing::{
    on_sim_work,
    panels::dialogs::loans::{BANK, BORROWER, COUNTRY, EXPIRY, ID, POINTER},
};
use eu4_harmony_core_native::objects::{
    campaign::functions::COUNTRY_NAME,
    gui::functions::{ADD_MONTHS, SET_FIRST_SHIELD, SET_SECOND_SHIELD},
    Country, Loan,
};
use eu4_harmony_core_world::{
    domain::{development::loans::ID_TYPE, dialogs::LoanKey},
    Tag,
};

pub(super) const BASE: GameFunction<3> = GameFunction::at(0x1066320);
pub(super) const TITLE: GameFunction<2> = GameFunction::at(0x10a0a70);
pub(super) const BODY: GameFunction<2> = GameFunction::at(0x10a0b40);
pub(super) const AGREE: GameFunction<3> = GameFunction::at(0x10a29e0);
pub(super) const DECLINE: GameFunction<3> = GameFunction::at(0x10a2a80);
const INFLATION: usize = 0x233e178;
const KIND: usize = 0x28;
const NUMBER: usize = 0x60;
const SIZE: usize = 0x258;
const BUTTON: usize = 0x68;
const STYLE: usize = 0x298;

pub(super) struct Window {
    key: LoanKey,
    country: bool,
    shield: Tag,
    title: Vec<u8>,
    description: Vec<u8>,
}

fn inflation(raw: i32) -> String {
    let value = raw.unsigned_abs();
    format!("{}{}.{:02}", if raw < 0 { "-" } else { "" }, value / 1000, value % 1000 / 10)
}
fn description(m: &Memory, loan: Loan, country: bool, lender: Tag) -> Result<Vec<u8>> {
    let amount = loan.amount(m)?;
    let (key, name, text) = if country {
        let ptr = COUNTRY_NAME.call(m, [&lender.0 as *const u64 as usize, 0, 0, 0])?;
        (c"REPAYCOUNTRY_DESC", c"COUNTRY", game_string::read(m, ptr)?)
    } else {
        (c"REPAYBANKLOAN_DESC", c"INF", inflation(m.i32(m.at(INFLATION))?).into_bytes())
    };
    let interest = loan.interest(m)?;
    // Native localisation distinguishes whole ducats (5) and interest (7).
    let mut fields = [[0u64; game_string::VALUE / 8]; 3];
    let count = if country { 2 } else { 3 };
    let mut made = 0;
    let result = (|| {
        for f in &mut fields[..count] {
            game_string::VALUE_NEW.call(m, [f.as_mut_ptr() as usize])?;
            made += 1;
        }
        for (f, (name, kind, raw)) in fields.iter_mut().zip([(c"AMOUNT", 5, amount), (name, 1, 0), (c"INT", 7, interest)]).take(count) {
            f[0] = name.as_ptr() as u64;
            f[KIND / 8] = kind;
            f[NUMBER / 8] = raw as u32 as u64;
        }
        game_string::append_checked(m, fields[1].as_mut_ptr() as usize + game_string::VALUE_TEXT, &text)?;
        game_string::written(m, |out| game_string::localize_into(m, out, key.as_ptr() as usize, fields.as_ptr() as usize, count)).map(|(_, s)| s)
    })();
    for f in fields[..made].iter_mut().rev() {
        game_string::VALUE_DESTROY.call(m, [f.as_mut_ptr() as usize])?;
    }
    result
}

impl Window {
    fn capture(m: &Memory, at: usize, country: bool, actor: usize, world: usize) -> Result<Self> {
        let loan = Loan::from_addr(at).ok_or("missing loan")?;
        let borrower = Tag(m.u64(actor + Country::TAG)?);
        let lender = loan.lender(m)?;
        let mut expiry_date = m.i32(world + World::DATE)?;
        ADD_MONTHS.call(m, [&mut expiry_date as *mut i32 as usize, 2])?;
        let key = LoanKey { loan_id: m.u64(at + ID_TYPE)?, borrower, expiry_date };
        let title = if country { c"REPAYCOUNTRY_TITLE" } else { c"REPAYBANKLOAN_TITLE" };
        Ok(Self {
            key,
            country,
            shield: if country { lender } else { borrower },
            title: game_string::localized(m, title.as_ptr() as usize)?,
            description: description(m, loan, country, lender)?,
        })
    }
    pub(super) fn show(self, m: &Memory, idler: usize) -> Result<()> {
        game_string::with_string(m, b"DefaultDialog", |template| {
            construct(
                m,
                idler,
                SIZE,
                |at| BASE.call(m, [at, idler, template]),
                |at| {
                    m.write(at, &m.at(if self.country { COUNTRY } else { BANK }).to_le_bytes())?;
                    m.write(at + POINTER, &0usize.to_le_bytes())?;
                    m.write(at + ID, &self.key.loan_id.to_le_bytes())?;
                    m.write(at + BORROWER, &self.key.borrower.0.to_le_bytes())?;
                    m.write(at + EXPIRY, &self.key.expiry_date.to_le_bytes())?;
                    game_string::with_string(m, &self.title, |s| TITLE.call(m, [at, s]))?;
                    game_string::with_string(m, &self.description, |s| BODY.call(m, [at, s]))?;
                    let window = m.ptr(at + GuiDialog::WINDOW)?;
                    if window == 0 {
                        return Err("missing repayment window".into());
                    }
                    let decline = if self.country { c"REFUSEPAY" } else { c"EXTENDLOAN" };
                    for (name, key, set) in [(c"AgreeButton", c"REPAYLOAN", AGREE), (c"DeclineButton", decline, DECLINE)] {
                        let button = m.call(m.vslot(window, BUTTON)?, &[window, name.as_ptr() as usize])?;
                        if button == 0 {
                            continue;
                        }
                        let style = m.call(m.vslot(button, STYLE)?, &[button])?;
                        game_string::with_output(m, |s| {
                            game_string::localize_into(m, s, key.as_ptr() as usize, 0, 0)?;
                            set.call(m, [window, s, style])
                        })?;
                    }
                    for shield in [SET_FIRST_SHIELD, SET_SECOND_SHIELD] {
                        shield.call(m, [window, self.shield.0 as usize, 0, 0, 1])?;
                    }
                    Ok(())
                },
            )
        })
    }
}
mid_hook! {
    REPAY(ctx) -> Bank = 0x33dda8, Country = 0x33dde1, Queued = 0x33dd41 => {
        let m = hooked_memory();
        let country = m.u8(ctx.rdi + Loan::LENDER + 7).unwrap_or_default() != 0;
        if !on_sim_work() || !panels::uses_ordered_inputs() {
            return if country { Exit::Country } else { Exit::Bank };
        }
        match Window::capture(&m, ctx.rdi, country, ctx.r14, ctx.r13) {
            Ok(window) => enqueue(Item::Loan(window)),
            Err(e) => {
                log_once!("drawing: loan terms unavailable: {e}");
            }
        }
        Exit::Queued
    }
}
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::mid_hook(0x33dda2, "80 7f 27 00 75 39", "Publish repayment terms", &REPAY).uses(&[Loan::LENDER + 7]),
        Point::keep(0x33dd9d, "b9 58 02 00 00", "Loan window size").uses(&[SIZE]),
        Point::keep(0x33dda8, "e8 27 55 6f 01", "Allocate bank window"),
        Point::keep(0x33dde1, "e8 ee 54 6f 01", "Allocate country window"),
        Point::keep(0x33dd41, "48 85 f6 0f 84 25 02 00 00", "Continue loan iteration"),
        Point::keep(0x33ddb4, "41 8b 8d d0 1d 00 00", "Loan date").uses(&[World::DATE]),
        Point::keep(0x33ddbf, "4d 8b 4e 20", "Borrower").uses(&[Country::TAG]),
        Point::keep(0x11bd098, "49 8b 56 20", "Loan shield").uses(&[Loan::LENDER]),
        Point::keep(0x11bc769, "41 8b 5f 28", "Loan rate").uses(&[Loan::INTEREST]),
        Point::keep(0x11bc830, "41 8b 7f 2c", "Loan amount").uses(&[Loan::AMOUNT]),
        Point::keep(0x11bc785, "8b 0d ed 19 18 01", "Bank loan inflation").uses(&[INFLATION]),
        Point::keep(0x14b2e2a, "43 8b 4c 06 28", "Localisation argument kind").uses(&[KIND]),
        Point::keep(0x14b2ed6, "43 8b 44 06 60", "Localisation numeric argument").uses(&[NUMBER]),
        Point::keep(0x11bc85a, "48 8d 05 ff 82 a8 00 48 89 45 a0 c7 45 c8 05 00 00 00 89 7d 00", "Whole ducat argument").uses(&[5]),
        Point::keep(0x11bc8af, "48 8d 05 2e 8c ba 00 48 89 45 70 c7 85 98 00 00 00 07 00 00 00 89 9d c0 00 00 00", "Interest argument").uses(&[7]),
        Point::keep(0x11bc929, "ff 50 68 48 8b 10 48 8b c8 ff 92 98 02 00 00", "Button lookup and label style").uses(&[BUTTON, STYLE]),
        Point::keep(BASE, "4c 8b dc 49 89 5b 10 49 89 4b 08", "Create diplomacy window"),
        Point::keep(TITLE, "40 53 48 83 ec 20 48 8b 49 08", "Set title"),
        Point::keep(BODY, "40 53 48 83 ec 20 48 8b 49 08", "Set description"),
        Point::keep(AGREE, "48 89 5c 24 18 48 89 6c 24 20", "Set agree label"),
        Point::keep(DECLINE, "48 89 5c 24 18 48 89 6c 24 20", "Set decline label"),
    ]
}
