use crate::conditions;
use crate::economy::GameText;
use crate::{
    commands::{write, Block},
    GResult, Tag,
};
use eu4_harmony_core_native::containers;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::{GameFunction, Point};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub princes: GameText,
    pub free_cities: GameText,
    pub status_sprite: GameText,
    pub diet_location: GameText,
    pub official: i32,
    pub heretic: i32,
    pub status: u32,
    pub empty_electors: u8,
    pub leagues: bool,
    pub may_vote: bool,
    pub candidates: Vec<Candidate>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub country: Tag,
    pub name: GameText,
    pub opinion: i16,
    pub value: GameText,
    pub vote: super::Choice,
}

impl View {
    pub(super) fn bytes(&self) -> usize {
        self.princes.byte_len()
            + self.free_cities.byte_len()
            + self.status_sprite.byte_len()
            + self.diet_location.byte_len()
            + self.candidates.capacity() * size_of::<Candidate>()
            + self.candidates.iter().map(|c| c.name.byte_len() + c.value.byte_len() + c.vote.bytes()).sum::<usize>()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub elector: bool,
    pub free_city: bool,
    pub vote_on_cooldown: bool,
    pub toggle: Option<Box<ReformVote>>,
    pub revoke: Option<Box<super::Choice>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReformVote {
    pub supports: bool,
    pub choice: super::Choice,
}

impl Entry {
    pub(super) fn bytes(&self) -> usize {
        self.toggle.as_ref().map_or(0, |vote| size_of::<ReformVote>() + vote.choice.bytes())
            + self.revoke.as_ref().map_or(0, |choice| size_of::<super::Choice>() + choice.bytes())
    }

    pub(super) fn choices(&self) -> impl Iterator<Item = &super::Choice> {
        self.toggle.iter().map(|vote| &vote.choice).chain(self.revoke.as_deref())
    }
}

/// The Holy Roman Empire and the Celestial Empire, in the world itself.
pub const HRE: usize = 0x15d0;
pub const CELESTIAL: usize = 0x1b40;

/// An empire's fields, the Holy Roman Empire's and the Celestial
/// Empire's alike.
pub mod field {
    /// Its emperor's tag.
    pub const EMPEROR: usize = 0x10;
    /// Its imperial authority, or the Celestial Empire's mandate, i32
    /// thousandths.
    pub const VALUE: usize = 0x18;
    /// The reforms it has passed, in order, a game array of pointers.
    pub const PASSED: usize = 0x20;
    /// Whether this emperor has revoked a reform (the Holy Roman Empire's).
    pub const REVOKED: usize = 0x504;
}

/// The imperial reforms' database: at `+0x10` the reforms in load order, a
/// `std::vector` of pointers.
pub const REFORMS: usize = 0x242bcd0;
pub const ORDER: usize = 0x10;
/// An imperial reform's fields.
pub mod reform {
    /// Its key.
    pub const KEY: usize = 0x10;
    /// The content trigger for whether the empire's view offers it.
    pub const POTENTIAL: usize = 0xae8;
    /// The token of the empire it is a reform of (`empire = hre`).
    pub const EMPIRE: usize = 0xbdc;
    /// The part of the view it is in (`gui_container`), a `std::string`.
    pub const CONTAINER: usize = 0xc28;
}
/// The empires' tokens, as a reform names its empire.
pub const HRE_TOKEN: u32 = 0x2749;
pub const CELESTIAL_TOKEN: u32 = 0x35b7;

/// `(reform, out) -> out`: the name the empire's view gives the reform.
pub const REFORM_NAME: GameFunction<2> = GameFunction::at(0x800300);
/// `(empire, tag, reform, reasons or null) -> bool`: whether the country
/// may pass the reform now, writing the view's reasons why not (the
/// empire's own check, its vtable's `+0x60`): the Holy Roman Empire's.
pub const MAY_PASS: GameFunction<4> = GameFunction::at(0x706890);
/// `(empire, reasons or null) -> bool`: whether the emperor may revoke the
/// last reform passed now.
pub const MAY_REVOKE: GameFunction<2> = GameFunction::at(0x7061e0);
/// The least imperial authority a reform is passed at
/// (`IMPERIAL_REFORM_COST`), an i32 of whole points: passing one takes all
/// the authority there is. What revoking one costs, an i32 of thousandths.
pub const REFORM_COST: usize = 0x233dad8;
pub const REVOKE_COST: usize = 0x233fb10;
/// How many reforms are read at most.
pub const MOST: usize = 10_000;

/// The Holy Roman Empire's membership and its incident, in the world.
pub mod world_field {
    /// Nonzero once the Empire is gone, u8.
    pub const GONE: usize = 0x1620;
    /// Whether each country is a member: a pointer to bytes, one for each
    /// country by its [`super::MEMBER_INDEX`].
    pub const MEMBERS: usize = 0x1648;
    /// How many princes the Empire has, i32, as the incident's options count
    /// their votes of them.
    pub const PRINCES: usize = 0x162c;
    /// The imperial incident in progress, a pointer to an [`super::incident`];
    /// null with none.
    pub const INCIDENT: usize = 0x1b18;
}
/// A country's index into [`world_field::MEMBERS`], i32.
pub const MEMBER_INDEX: usize = 0x14b8;
/// The imperial incident in progress.
pub mod incident {
    /// Its definition, a pointer to a [`super::definition`].
    pub const DEFINITION: usize = 0x0;
    /// The scope its options are asked in, a scope of the game's own.
    pub const SCOPE: usize = 0x8;
    /// The option the emperor favors, i32.
    pub const FAVORED: usize = 0xd8;
    /// The day the emperor's choice comes into effect, i32, as the game
    /// keeps dates.
    pub const ENDS: usize = 0xe0;
    /// The members' picks, a game array of 12-byte entries: the member's tag
    /// (u64) and the option it supports (i32, at [`VOTE_OPTION`]).
    pub const VOTES: usize = 0xe8;
    pub const VOTE_SIZE: usize = 0xc;
    pub const VOTE_OPTION: usize = 0x8;
}
/// An imperial incident as its file defines it.
pub mod definition {
    /// Its key, a `std::string`, which is also the localisation key of its
    /// name.
    pub const KEY: usize = 0x8;
    /// The id of its event, a `std::string`: the event's options are the
    /// incident's.
    pub const EVENT: usize = 0x28;
}
/// How many votes are read at most.
pub const MOST_VOTES: usize = 1_000;

pub(super) fn points() -> Vec<Point> {
    vec![
        // The database's maker, which keeps it in the global.
        Point::keep(0x80144ausize, "48 8b 05 7f a8 c2 01", "imperial reforms database").uses(&[REFORMS]),
        // The empire's reforms walk the database's vector, keeping those
        // of its token.
        Point::keep(0x701baeusize, "48 8b 50 18 4c 8b 40 10", "imperial reforms in order").uses(&[ORDER]),
        Point::keep(0x701be8usize, "39 87 dc 0b 00 00", "reform's empire").uses(&[reform::EMPIRE]),
        // The enact command's check picks the empire by the reform's token.
        Point::keep(0x7f3d5dusize, "41 8b 80 dc 0b 00 00 3d 49 27 00 00", "reform of the Holy Roman Empire"),
        Point::keep(0x7f3d7busize, "3d b7 35 00 00", "reform of the Celestial Empire"),
        Point::keep(0x7f3d72usize, "48 81 c1 d0 15 00 00", "the Holy Roman Empire in the world").uses(&[HRE]),
        Point::keep(0x7f3d89usize, "48 81 c1 40 1b 00 00", "the Celestial Empire in the world").uses(&[CELESTIAL]),
        Point::keep(0x7f3d9busize, "48 8b 51 10", "emperor").uses(&[field::EMPEROR]),
        // The Holy Roman Empire's check reads the passed reforms and the
        // authority, and asks the cost.
        Point::keep(0x706a47usize, "49 63 45 34", "passed reforms count").uses(&[field::PASSED + containers::ARRAY_COUNT]),
        Point::keep(0x706a58usize, "49 8b 45 28", "passed reforms").uses(&[field::PASSED + containers::ARRAY_DATA]),
        Point::keep(0x706f88usize, "45 8b 45 18", "imperial authority").uses(&[field::VALUE]),
        Point::keep(0x706f60usize, "8b 0d 72 6b c3 01", "imperial reform cost").uses(&[REFORM_COST]),
        Point::keep(0x706368usize, "44 8b 05 a1 97 c3 01", "revoke cost").uses(&[REVOKE_COST]),
        Point::keep(0x7062c9usize, "80 b9 04 05 00 00 00", "reform revoked").uses(&[field::REVOKED]),
        // The Celestial Empire's check asks the reform's potential, and the
        // Empire's view sorts reforms by their container.
        Point::keep(0x7135afusize, "48 8d 8b e8 0a 00 00", "reform potential").uses(&[reform::POTENTIAL]),
        Point::keep(0x115ece3usize, "49 8d 8e 28 0c 00 00", "reform container").uses(&[reform::CONTAINER]),
        Point::keep(0x7f3b75usize, "48 8b 5b 50", "enact command's reform"),
        Point::keep(0x7f3b81usize, "48 83 c3 10", "reform key").uses(&[reform::KEY]),
        Point::keep(REFORM_NAME, "48 89 5c 24 08 57 48 83 ec 50 48 8b da 48 8b f9", "reform name"),
        Point::keep(MAY_PASS, "48 89 5c 24 08 4c 89 4c 24 20 4c 89 44 24 18 55 56 57 41 54 41 55", "may pass an imperial reform"),
        Point::keep(MAY_REVOKE, "48 89 5c 24 08 55 48 8b ec 48 81 ec 80 00 00 00 48 8b da", "may revoke an imperial reform"),
        // The pick command's check: the Empire standing, the member's byte,
        // the incident, its event's id, its options and the scope they are
        // asked in.
        Point::keep(0xc19d0usize, "80 ba 20 16 00 00 00", "the Empire gone").uses(&[world_field::GONE]),
        Point::keep(0xc19f7usize, "48 63 81 b8 14 00 00", "a country's member index").uses(&[MEMBER_INDEX]),
        Point::keep(0xc19feusize, "48 03 82 48 16 00 00", "the Empire's members").uses(&[world_field::MEMBERS]),
        Point::keep(0xc1a1fusize, "48 8b 9a 18 1b 00 00", "imperial incident").uses(&[world_field::INCIDENT]),
        Point::keep(0xc1a2fusize, "48 8b 0b 48 85 c9", "incident's definition"),
        Point::keep(0xc1a3busize, "48 83 c1 28", "incident's event").uses(&[definition::EVENT]),
        Point::keep(0xc1a6eusize, "48 8d 53 08", "incident's scope").uses(&[incident::SCOPE]),
        // The view's option row: the emperor's favored option, the members'
        // picks, and the princes they are counted of; and the title's day.
        Point::keep(0x1162bd0usize, "8b 8d d8 00 00 00", "incident's favored option").uses(&[incident::FAVORED]),
        Point::keep(0x1162be9usize, "48 8b 8d f0 00 00 00", "incident's votes").uses(&[incident::VOTES + containers::ARRAY_DATA]),
        Point::keep(0x1162bf0usize, "48 63 95 fc 00 00 00", "incident's votes count").uses(&[incident::VOTES + containers::ARRAY_COUNT]),
        Point::keep(0x1162cd3usize, "39 4a 08", "a vote's option").uses(&[incident::VOTE_OPTION]),
        Point::keep(0x1162ce4usize, "8b 9b 2c 16 00 00", "the Empire's princes").uses(&[world_field::PRINCES]),
        Point::keep(0x1161167usize, "49 8d 89 e0 00 00 00", "incident's end").uses(&[incident::ENDS]),
        Point::keep(0x70d29eusize, "48 8d 51 08", "incident's key").uses(&[definition::KEY]),
    ]
}

/// The reforms of the empire of `token` whose conditions for being offered
/// hold for `player`, in load order.
pub fn offered(m: &Memory, player: Tag, token: u32) -> GResult<Vec<usize>> {
    let database = m.ptr(m.at(REFORMS))?;
    if database == 0 {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for reform in containers::pointers(m, database + ORDER, MOST)? {
        if m.u32(reform + reform::EMPIRE)? == token && conditions::holds(m, reform + reform::POTENTIAL, player, 0)? {
            out.push(reform);
        }
    }
    Ok(out)
}

/// The reforms the empire at `empire` has passed.
pub fn passed(m: &Memory, empire: usize) -> GResult<Vec<usize>> {
    Ok(containers::array(m, empire + field::PASSED, MOST)?)
}

/// The enact command: the reform by its key. The command names no country:
/// the game enacts it as the empire's emperor.
pub fn written_pass(reform: &str) -> String {
    write("enact_imperial_reform", Block::new().quoted("which", reform))
}

/// The revoke command: the emperor's tag.
pub fn written_revoke(emperor: Tag) -> String {
    write("revoke_imperial_reform", Block::new().block("members", Block::new().tag("dummy", emperor.letters())))
}

pub(super) fn written_election(elector: Tag, target: Tag) -> String {
    write("cast_electoral_vote_command", Block::new().tag("elector", elector.letters()).tag("target", target.letters()))
}

pub(super) fn written_vote(actor: Tag, index: i32) -> String {
    write("hre_vote", Block::new().tag("country", actor.letters()).word("index", index))
}

pub(super) fn written_leave(actor: Tag) -> String {
    write("leave_hre", Block::new().tag("country", actor.letters()))
}

pub(super) fn written_join(actor: Tag) -> String {
    write("join_hre", Block::new().block("members", Block::new().tag("dummy", actor.letters())))
}

pub(super) fn written_add(actor: Tag) -> String {
    write("add_all_provinces_to_hre", Block::new().block("members", Block::new().tag("dummy", actor.letters())))
}

pub(super) fn written_dismantle(actor: Tag) -> String {
    write("dismantleHRE", Block::new().tag("country", actor.letters()))
}

/// The pick command: the member's tag and the option's number, in that
/// order, both under `dummy`, as its writer (`0xc88b0`) writes them.
pub fn written_pick(member: Tag, option: u32) -> String {
    write("pick_imperial_incident_option", Block::new().block("members", Block::new().tag("dummy", member.letters()).word("dummy", option)))
}
