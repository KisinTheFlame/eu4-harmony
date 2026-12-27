use super::{effect_lines, highlights, text, trim, Choice, GResult, GameText, Tip};
use crate::{commands::DecisionSeed, conditions::Scope};
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{
        campaign::event_text,
        world::decision::{BANNER_FLAG, BANNER_RGBA, BANNER_TYPE, EFFECT, ORDER},
    },
    points::{GameFunction, Point},
};

/// All four categories are rebuilt together. One signed seed therefore
/// identifies the scopes of every row in this particular list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Binding {
    list: u64,
    seed: i32,
}

impl Binding {
    pub(super) fn refresh(previous: Option<Self>, list: u64, current: DecisionSeed) -> Self {
        previous.filter(|old| old.list == list).unwrap_or(Self { list, seed: current.0 })
    }

    pub(super) fn seed(self) -> DecisionSeed {
        DecisionSeed(self.seed)
    }
}

pub const MAJOR: usize = 0x20c;
const HIGHLIGHT: usize = 0x120;
const TITLE: GameFunction<3> = GameFunction::at(0x487b30);
const DESCRIPTION: GameFunction<3> = GameFunction::at(0x487bf0);
const MAJOR_RED: usize = 0x1fc2350;
const MAJOR_GREEN: usize = 0x1fc233c;
const MAJOR_BLUE: usize = 0x1fc2340;
const ORDINARY_RED: usize = 0x1fc2344;
const ORDINARY_GREEN: usize = 0x1fc2348;
const ORDINARY_BLUE: usize = 0x1fc234c;
const COLOR_TYPE: usize = 0x165;

pub fn points() -> Vec<Point> {
    vec![
        Point::keep(0x1063985, "49 81 c0 20 01 00 00 48 8d 54 24 20 48 8b ce e8 47 74 db ff", "Decision province highlight trigger").uses(&[HIGHLIGHT]),
        Point::keep(0x10633f5, "83 be 34 01 00 00 00", "Decision highlight condition count")
            .uses(&[HIGHLIGHT + eu4_harmony_core_native::containers::ARRAY_COUNT]),
        Point::keep(TITLE, "48 89 5c 24 08 57 48 81 ec 80 00 00 00 49 8b d8", "Expand a decision title"),
        Point::keep(DESCRIPTION, "48 89 5c 24 10 57 48 81 ec 80 00 00 00 49 8b d8", "Expand a decision description"),
        Point::keep(0x1063241, "48 8d 8b 98 01 00 00", "Decision effects").uses(&[EFFECT]),
        Point::keep(0x1062e17, "8b 81 48 02 00 00", "Decision banner color type").uses(&[BANNER_TYPE]),
        Point::keep(0x1062e2d, "0f 10 81 50 02 00 00 0f 11 44 24 30 0f b6 81 60 02 00 00", "Decision banner color").uses(&[BANNER_RGBA, BANNER_FLAG]),
        Point::keep(0x1062de0, "c7 44 24 28 65 01 00 00", "Default decision color type").uses(&[COLOR_TYPE]),
        Point::keep(0x1062d85, "f3 0f 10 1d c3 f5 f5 00 f3 0f 10 0d a7 f5 f5 00 f3 0f 10 15 a3 f5 f5 00", "Default major decision color").uses(&[
            MAJOR_RED,
            MAJOR_GREEN,
            MAJOR_BLUE,
        ]),
        Point::keep(0x1062d9f, "f3 0f 10 1d 9d f5 f5 00 f3 0f 10 0d 99 f5 f5 00 f3 0f 10 15 95 f5 f5 00", "Default decision color").uses(&[
            ORDINARY_RED,
            ORDINARY_GREEN,
            ORDINARY_BLUE,
        ]),
        // The decisions view walks the vector, asks `potential` then `allow`
        // (each a content trigger's children, at its `+8` and `+0x14`), and
        // sorts out the major ones.
        Point::keep(0xfcb295usize, "e8 c6 ce 4b ff 48 83 c0 10", "decisions view's walk").uses(&[ORDER]),
        Point::keep(0xfcb2f6usize, "49 8b 76 38 49 63 46 44", "decisions view's potential"),
        Point::keep(0xfcb33busize, "49 8b b6 b0 00 00 00 49 63 86 bc 00 00 00", "decisions view's allow"),
        Point::keep(0xfcb376usize, "41 80 be 0c 02 00 00 00", "decisions view's major").uses(&[MAJOR]),
    ]
}

/// The four channels travel as their original float bits. The native color
/// object's vtable is supplied only when the GUI applies the tint.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Banner {
    pub kind: u32,
    pub rgba: [u32; 4],
    pub flag: u8,
}

fn banner(m: &Memory, at: usize, major: bool) -> GResult<Banner> {
    let mut rgba = [0; 4];
    for (i, channel) in rgba.iter_mut().enumerate() {
        *channel = m.u32(at + BANNER_RGBA + i * size_of::<u32>())?;
    }
    if rgba.iter().any(|&bits| f32::from_bits(bits) != 0.0) {
        return Ok(Banner { kind: m.u32(at + BANNER_TYPE)?, rgba, flag: m.u8(at + BANNER_FLAG)? });
    }
    let rgb = if major { [MAJOR_RED, MAJOR_GREEN, MAJOR_BLUE] } else { [ORDINARY_RED, ORDINARY_GREEN, ORDINARY_BLUE] };
    for (channel, rva) in rgba.iter_mut().zip(rgb) {
        *channel = (f32::from_bits(m.u32(m.at(rva))?) / 255.0).to_bits();
    }
    rgba[3] = 1f32.to_bits();
    Ok(Banner { kind: COLOR_TYPE as u32, rgba, flag: 1 })
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub id: u64,
    pub major: bool,
    pub muted: bool,
    pub title: GameText,
    pub description: Tip,
    pub info: Tip,
    pub targets: Box<[crate::domain::ProvinceId]>,
    pub sprite: GameText,
    pub banner: Banner,
    pub notice: Choice,
    pub select: Choice,
}

impl Row {
    pub(super) fn bytes(&self) -> usize {
        self.title.byte_len()
            + self.description.bytes()
            + self.info.bytes()
            + std::mem::size_of_val(&*self.targets)
            + self.sprite.byte_len()
            + self.notice.bytes()
            + self.select.bytes()
    }
}

pub(super) fn row(m: &Memory, at: usize, key: &str, ctx: &crate::Ctx, seed: DecisionSeed, highlights: &mut highlights::Highlights) -> GResult<Row> {
    let player = ctx.player;
    let mut scope = Scope::seeded(m, player, 0, seed)?;
    let major = m.u8(at + MAJOR)? != 0;
    let title = text(game_string::written(m, |out| TITLE.call(m, [at, out, scope.address()]))?.1)?;
    // These branches are independent hovers in the game. Starting only
    // the cursors over would leave scope values and event targets behind.
    let mut scope = Scope::seeded(m, player, 0, seed)?;
    let raw = game_string::written(m, |out| DESCRIPTION.call(m, [at, out, scope.address()]))?.1;
    let description = Tip::from(text(event_text(m, scope.address(), &raw)?)?);
    // The info click builds a fresh player scope, independently of the
    // seeded decision scope used for the condition text and command.
    let targets = highlights.capture(m, ctx, player, at + HIGHLIGHT)?;
    let mut scope = Scope::seeded(m, player, 0, seed)?;
    let info = highlights::conditions(m, trim(m, &scope.formatted_lines(at + eu4_harmony_core_native::objects::world::decision::ALLOW)?)?, &targets)?;
    let mut scope = Scope::seeded(m, player, 0, seed)?;
    let effects = effect_lines(m, at + EFFECT, scope.address())?;
    Ok(Row {
        major,
        title,
        description,
        info,
        targets,
        sprite: text(format!("GFX_{key}").into_bytes())?,
        banner: banner(m, at, major)?,
        select: Choice { title: trim(m, effects.as_bytes())?, ..Default::default() },
        ..Default::default()
    })
}
