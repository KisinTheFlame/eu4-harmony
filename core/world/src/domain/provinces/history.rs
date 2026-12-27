//! The native entry formatter walks compound events and localizes the same
//! sixteen event types as the province window. Its caller also owns the GUI,
//! so stop at the two output vectors and copy only their display values.
use super::*;
use crate::domain::CheckedCall;
use eu4_harmony_core_native::{containers, game_heap, objects::list};

const FIRST: usize = 0x50;
static FORMAT: CheckedCall<3> = CheckedCall::direct(0x133a0cd, "e8 ce f6 ff ff", "Append province history dates and descriptions");
static YEAR: CheckedCall<1> = CheckedCall::direct(0x133a3fe, "e8 6d 59 d9 fe", "Province history year");
static MONTH: CheckedCall<3> = CheckedCall::direct(0x133a4e3, "e8 b8 d0 18 00", "Province history short month");
static DAY: CheckedCall<1> = CheckedCall::direct(0x133a4ec, "e8 2f dc 18 00", "Province history day within month");

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x133a096, "48 8b 5a 50", "First province history node").uses(&[FIRST]),
        Point::keep(0x133a0ca, "48 8b 0b", "Province history event"),
        Point::keep(0x133a0d2, "48 8b 43 10", "Next province history node").uses(&[list::NEXT]),
        FORMAT.point(),
        YEAR.point(),
        MONTH.point(),
        DAY.point(),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryRow {
    pub year: GameText,
    pub date: GameText,
    pub description: GameText,
}

impl HistoryRow {
    pub(super) fn bytes(&self) -> usize {
        self.year.byte_len() + self.date.byte_len() + self.description.byte_len()
    }
}

#[derive(Default)]
struct Events {
    dates: [usize; 3],
    descriptions: [usize; 3],
}

impl Events {
    fn read(&mut self, m: &Memory, province: Province) -> GResult<Vec<HistoryRow>> {
        let first = m.ptr(province.addr() + FIRST)?;
        for node in containers::chain(m, first, list::NEXT, containers::MOST)? {
            let entry = m.ptr(node)?;
            if entry != 0 {
                FORMAT.target().call(m, [entry, self.dates.as_mut_ptr() as usize, self.descriptions.as_mut_ptr() as usize])?;
            }
        }
        let count = containers::span(self.dates[0], self.dates[1], size_of::<i32>(), containers::MOST)?;
        if count != containers::span(self.descriptions[0], self.descriptions[1], game_string::OBJECT, containers::MOST)? {
            return Err("province history dates and descriptions disagree".to_string().into());
        }
        let mut rows = Vec::new();
        let mut previous = 0;
        for i in 0..count {
            let at = self.dates[0] + i * size_of::<i32>();
            let year = YEAR.target().call(m, [at])? as i32;
            if year <= 1 {
                continue;
            }
            let mut date = game_string::written(m, |out| MONTH.target().call(m, [at, out, 1]))?.1;
            date.push(b' ');
            date.extend((DAY.target().call(m, [at])? as i32 + 1).to_string().bytes());
            let description = game_string::read(m, self.descriptions[0] + i * game_string::OBJECT)?;
            for line in description.strip_suffix(b"\n").unwrap_or(&description).split(|&b| b == b'\n') {
                rows.push(HistoryRow {
                    year: if year == previous { GameText::empty() } else { text(year.to_string())? },
                    date: text(&date)?,
                    description: text(line.strip_suffix(b"\r").unwrap_or(line))?,
                });
                previous = year;
            }
        }
        Ok(rows)
    }

    fn release(self, m: &Memory) -> GResult<()> {
        // Both vectors belong to the game heap, even on a failed read. Try
        // every destructor and both frees before propagating the first error.
        let mut result = Ok(());
        for at in (self.descriptions[0]..self.descriptions[1]).step_by(game_string::OBJECT) {
            result = result.and(game_string::destroy_checked(m, at));
        }
        result = result.and(game_heap::free_vector(m, self.descriptions));
        result.and(game_heap::free_vector(m, self.dates))?;
        Ok(())
    }
}

pub(super) fn capture(m: &Memory, province: Province) -> GResult<Vec<HistoryRow>> {
    let mut events = Events::default();
    let result = events.read(m, province);
    events.release(m)?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};
    use std::cell::Cell;

    thread_local! {
        static FREED: Cell<usize> = const { Cell::new(0) };
        static DESTROYED: Cell<usize> = const { Cell::new(0) };
    }

    fn image() -> Image {
        extern "C" fn format(entry: &[usize; 2], dates: &mut [usize; 3], descriptions: &mut [usize; 3]) {
            if dates[0] == 0 {
                dates[0] = entry[0];
                descriptions[0] = entry[1];
            }
            dates[1] = entry[0] + size_of::<i32>();
            dates[2] = dates[1];
            descriptions[1] = entry[1] + game_string::OBJECT;
            descriptions[2] = descriptions[1];
        }
        extern "C" fn year(date: &i32) -> i32 {
            *date / 100
        }
        extern "C" fn month(_: usize, out: *mut u8, short: usize) {
            if short == 1 {
                unsafe { game_string::set_inline(out, b"F\xe9v") };
            }
        }
        extern "C" fn day(date: &i32) -> i32 {
            *date % 100
        }
        extern "C" fn delete(_: usize, size: usize) {
            FREED.set(FREED.get() + size);
        }
        extern "C" fn destroy(_: usize) {
            DESTROYED.set(DESTROYED.get() + 1);
        }
        FREED.set(0);
        DESTROYED.set(0);
        let image = Image::new();
        image
            .function(FORMAT.target().rva(), format as *const ())
            .function(YEAR.target().rva(), year as *const ())
            .function(MONTH.target().rva(), month as *const ())
            .function(DAY.target().rva(), day as *const ())
            .function(game_heap::DELETE.rva(), delete as *const ())
            .function(game_string::DESTROY_AT.rva(), destroy as *const ());
        image
    }

    #[test]
    fn history_skips_setup_and_groups_localized_lines_in_linked_order() {
        let image = image();
        let dates = [100i32, 144400, 144409, 144527];
        let descriptions = Object::new(4 * game_string::OBJECT)
            .string(0, "setup")
            .string(game_string::OBJECT, "a\nb")
            .string(2 * game_string::OBJECT, "c")
            .string(3 * game_string::OBJECT, "d");
        let events = dates.iter().enumerate().map(|(i, date)| {
            let entry = Object::new(16).u64(0, std::ptr::from_ref(date) as u64).u64(8, (descriptions.at() + i * game_string::OBJECT) as u64);
            (entry, false)
        });
        let object = Object::new(Province::SIZE).list(FIRST, events.collect());
        let rows = capture(image.memory(), Province::from_addr(object.at()).unwrap()).unwrap();
        let row = |year, date, description| HistoryRow { year: text(year).unwrap(), date: text(date).unwrap(), description: text(description).unwrap() };
        assert_eq!(rows, [row("1444", b"F\xe9v 1".as_slice(), "a"), row("", b"F\xe9v 1", "b"), row("", b"F\xe9v 10", "c"), row("1445", b"F\xe9v 28", "d"),]);
        assert_eq!(DESTROYED.get(), 4 + 3);
        assert_eq!(FREED.get(), size_of_val(&dates) + 4 * game_string::OBJECT);
    }

    #[test]
    fn history_releases_both_vectors_even_when_the_outputs_disagree() {
        let image = image();
        let dates = [144400i32, 144401];
        let description = Object::new(game_string::OBJECT).string(0, "a");
        let events = dates.iter().map(|date| {
            let entry = Object::new(16).u64(0, std::ptr::from_ref(date) as u64).u64(8, description.at() as u64);
            (entry, false)
        });
        let object = Object::new(Province::SIZE).list(FIRST, events.collect());
        assert!(capture(image.memory(), Province::from_addr(object.at()).unwrap()).is_err());
        assert_eq!(DESTROYED.get(), 1);
        assert_eq!(FREED.get(), size_of_val(&dates) + game_string::OBJECT);
    }
}
