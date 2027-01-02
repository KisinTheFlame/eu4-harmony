use crate::commands::{write, Block};
use crate::{conditions, content, power, Country, GResult, Tag};
pub use eu4_harmony_core_domain::internal::denominations::Reform;
use eu4_harmony_core_native::containers;
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{ChurchAspect, CountryManager, GuruTeaching, ProvinceState, Religion};
use eu4_harmony_core_native::points::{GameFunction, Point};
use eu4_harmony_remote::choices::{Amount, Choice, PowerKind, Resource};

/// The personal deities' database, made on first use by its getter
/// (`0x7e6910`): the deities at `+0x10`, a `std::vector` of pointers, in file
/// order.
pub const DEITIES: usize = 0x242bca8;
pub const DEITY_LIST: usize = 0x10;
/// A deity: its key, its conditions for being offered (`potential`) and for
/// being followed (`trigger`). A condition's reader is its part at
/// [`READER`], which the deity's reader hands the block.
pub const DEITY_KEY: usize = 0x10;
pub const DEITY_POTENTIAL: usize = 0x278;
pub const DEITY_TRIGGER: usize = 0x2f0;
pub const READER: usize = 0x38;
/// The game's no-deity, which a country follows while it follows none, and
/// which the deities' database holds among the deities.
pub const NO_DEITY: usize = 0x233fe90;
/// The cults: a `std::vector` of pointers of the game's own, its first and
/// its end, in file order, and the game's no-cult object (`nocult`), which a
/// country that uses cults follows while it has none, and which the vector
/// holds among the cults.
pub const CULTS: usize = 0x2328a78;
pub const NO_CULT: usize = 0x245b190;
/// A cult: its key and its conditions for being embraced (`allow`).
pub const CULT_KEY: usize = 0x10;
pub const CULT_ALLOW: usize = 0x200;
/// `(religion) -> bool`: whether the religion has personal deities, and
/// cults (and the expansion that brings them).
pub const HAS_DEITIES: GameFunction<1> = GameFunction::at(0xa7eda0);
pub const HAS_CULTS: GameFunction<1> = GameFunction::at(0xa7ee00);
/// `(country, reasons or null) -> bool`: whether the country may follow
/// another deity now (not during a regency), and embrace a cult now (not
/// during a regency, and only while it follows none), writing the regency's
/// line into the `std::string`.
pub const MAY_CHANGE_DEITY: GameFunction<2> = GameFunction::at(0x3d6e70);
pub const MAY_CHANGE_CULT: GameFunction<2> = GameFunction::at(0x3d7850);

/// A religion's church aspects, which a church of its chooses among
/// (Protestantism's), and its blessings (the Copts', the Zoroastrians'):
/// `std::vector`s of pointers to aspects (`common/church_aspects`).
pub const RELIGION_ASPECTS: usize = 0x730;
pub const RELIGION_BLESSINGS: usize = 0x760;
/// A country's church, at [`Country::CHURCH`]: its church power, i32
/// thousandths, and its slots, a `std::vector` of pointers to the aspects
/// chosen, the game's no-aspect ([`NO_ASPECT`]) in a free one.
pub const CHURCH_POWER: usize = 0x10;
pub const CHURCH_SLOTS: usize = 0x20;
/// The game's no-aspect, a pointer to it.
pub const NO_ASPECT: usize = 0x2458be0;
/// `(church, aspect, reasons or null) -> bool`: whether the church may take
/// the aspect into a free slot now (a free slot, the church power), with the
/// church's tooltip lines; the command's operation 0.
pub const MAY_ADD_ASPECT: GameFunction<3> = GameFunction::at(0x7f8e70);
/// `(church, reasons or null) -> bool`: whether the church's aspects may be
/// changed now (stability), which removing one asks.
pub const MAY_CHANGE_ASPECTS: GameFunction<2> = GameFunction::at(0x7f9610);
/// `(country, blessing, reasons or null) -> bool`: whether the country may
/// take the blessing now (its religion's, the holy sites kept), the
/// blessing command's check.
pub const MAY_BLESS: GameFunction<3> = GameFunction::at(0x37adb0);
/// The church aspect command's operations: taking an aspect into a free
/// slot, and removing one.
pub const ADD: u8 = 0;
pub const REMOVE: u8 = 1;

/// A reform group, laid out as an idea group: its reforms (a `std::vector`
/// of pointers), its `can_buy_idea` and its category, the kind of monarch
/// power a reform is spent in.
pub const REFORM_GROUP_REFORMS: usize = 0x30;
pub const REFORM_GROUP_CAN_BUY: usize = 0xc0;
pub const REFORM_GROUP_CATEGORY: usize = 0x570;
/// A reform, an idea of the reforms' own database: its key and its index
/// there, which the spending names it by.
pub const REFORM_KEY: usize = 0x158;
pub const REFORM_INDEX: usize = 0x1a0;
/// The spending's kind for passing a religious reform.
pub const BUY_RELIGIOUS_REFORM: i32 = 31;
/// `(country, tag out, i32 out)`: whom the country would learn from in
/// reforming its religion; the tag out's valid byte (`+7`) is set when there
/// is one, as the reform command's check asks.
pub const REFORM_SPONSOR: GameFunction<3> = GameFunction::at(0x3cd850);

/// The fervor effects' database (`common/fervor`), made on first use by its
/// getter (`0x735500`): the effects at `+0x10`, a `std::vector` of pointers,
/// in file order, which the toggle command names an effect by its place in.
pub const FERVOR_EFFECTS: usize = 0x242bc20;
pub const FERVOR_LIST: usize = 0x10;
/// A fervor effect, of class [`FERVOR_CLASS`]: its key, which the toggle
/// command names it by, its cost in fervor, whole, and its `potential`,
/// which the view lists it by. The list also holds the game's placeholder,
/// `nullfervor`, of another class.
pub const FERVOR_CLASS: usize = 0x1cae138;
pub const FERVOR_KEY: usize = 0x10;
pub const FERVOR_COST: usize = 0x5c;
pub const FERVOR_POTENTIAL: usize = 0x210;
/// A country's fervor ([`Country::FERVOR`]): the effects active, a
/// `std::vector` of pointers, and its fervor, i32 thousandths.
pub const FERVOR_ACTIVE: usize = 0x10;
pub const FERVOR_VALUE: usize = 0x28;
/// `(religion) -> bool`: whether the religion uses fervor (the Reformed).
pub const HAS_FERVOR: GameFunction<1> = GameFunction::at(0xa7b5c0);
/// `(fervor, effect, reasons or null) -> bool`: whether the country may turn
/// the effect on now, with the view's lines: its conditions and its cost.
pub const MAY_ENABLE_FERVOR: GameFunction<3> = GameFunction::at(0x736a40);

/// `(religion) -> bool`: whether the religion harmonizes (Confucianism).
pub const HAS_HARMONY: GameFunction<1> = GameFunction::at(0xa7eed0);
/// `(country, list, i32 out or null, _)`: the religions and religion groups
/// the country may harmonize with now, into a list of [`CANDIDATE`]-byte
/// entries, each a religion of its own religion's group (and no group) or a
/// group of another (and no religion), as the harmonize command's check
/// asks; the list is the game's small vector of [`CANDIDATE_LIST`]'s class,
/// its storage inline.
pub const HARMONY_CANDIDATES: GameFunction<4> = GameFunction::at(0x3ec460);
pub const CANDIDATE_LIST: usize = 0x1c40840;
pub const CANDIDATE: usize = 0x18;
/// The most candidates the framework's list holds without the game growing
/// it: more religions than any game has.
pub const MOST_CANDIDATES: usize = 512;
/// A religion's group; a group starts with a `std::vector` of pointers to
/// its religions.
pub const RELIGION_GROUP: usize = Religion::GROUP;

/// `(religion) -> bool`: whether the religion has icons (Orthodoxy).
pub const HAS_ICONS: GameFunction<1> = GameFunction::at(0xa7ec60);
/// A religion's icons, a `std::vector` of pointers, which the icon command
/// names one by its place in; an icon's key, a `std::string`, which the
/// game looks icons up by (`0xa7a8b0`).
pub const RELIGION_ICONS: usize = 0x7b8;
pub const ICON_KEY: usize = 0x158;
/// `(country, icon, reasons or null) -> bool`: whether the country may
/// commission the icon now, with the view's lines (the icon commissioned
/// already, too little patriarch authority, its conditions).
pub const MAY_COMMISSION_ICON: GameFunction<3> = GameFunction::at(0x404f20);
/// What an icon costs in patriarch authority, i32 thousandths
/// (`ORTHODOX_ICON_AUTHORITY_COST`).
pub const ICON_COST: usize = 0x233dc28;
/// `(state, reasons or null) -> bool`: whether a metropolitan may be
/// consecrated in the state, with the province view's lines.
pub const MAY_CONSECRATE: GameFunction<2> = GameFunction::at(0xabf060);

/// A religion group's Islamic schools, a pointer to their database, null
/// for a group with none: the database's schools at `+0x20`, the game's
/// own array (a pointer each, the count at `+0x2c`), as the school lookup
/// (`0xdacf90`) and the view's button (`0xfd9fb0`) read them.
pub const GROUP_SCHOOLS: usize = 0xa0;
pub const SCHOOLS_DATA: usize = 0x20;
pub const SCHOOLS_COUNT: usize = 0x2c;
/// A religion group's key, a `std::string`, as the school's writer writes it.
pub const GROUP_KEY: usize = Religion::GROUP_KEY;
/// A school's key, a `std::string`; its religion group; its
/// `potential_invite_scholar` and its `can_invite_scholar`, content
/// triggers, asked of the inviting country with the sending one as FROM.
pub const SCHOOL_KEY: usize = 0x150;
pub const SCHOOL_GROUP: usize = 0x170;
pub const SCHOOL_POTENTIAL: usize = 0x180;
pub const SCHOOL_CAN: usize = 0x1f8;
/// Whether a country may invite a scholar of a school now: `(school, tag,
/// 0) -> bool`, true when a country following the school other than itself
/// meets the school's two triggers with it; it writes no lines. The invite
/// command's check ends in it.
pub const MAY_INVITE: GameFunction<3> = GameFunction::at(0xdaace0);
/// The tokens of the school block's two keys: the group and the school.
pub const GROUP_TOKEN: u32 = 0x2988;
pub const SCHOOL_TOKEN: u32 = 0x3724;

/// The holy orders' database, made on first use by its getter
/// (`0x7ee9b0`): its file-order array at `+0x08` (count at `+0x14`) and an
/// `std::unordered_map` of the orders by key, its list's head at `+0x20`,
/// each node's key a `std::string` at `+0x10` and the order at `+0x30`, as
/// the lookup (`0x70f9b0`) reads them.
pub const HOLY_ORDERS: usize = 0x242bcb0;
pub const HOLY_ORDERS_DB: GameFunction<0> = GameFunction::at(0x7ee9b0);
pub const ORDERS_DATA: usize = containers::ARRAY_DATA;
pub const ORDERS_COUNT: usize = containers::ARRAY_COUNT;
pub const ORDERS_HEAD: usize = 0x20;
pub const ORDER_NODE_KEY: usize = 0x10;
pub const ORDER_NODE_VALUE: usize = 0x30;
/// An order's key, sprite name, modifier set (with its summary formatter
/// slot), `trigger`, and the kind of monarch power it costs (0
/// administrative, 1 diplomatic, 2 military), as the province view and the
/// establish command's check and execute read them.
pub const ORDER_KEY: usize = 0x10;
pub const ORDER_SPRITE: usize = 0x30;
pub const ORDER_TRIGGER: usize = 0xc0;
pub const ORDER_MODIFIERS: usize = 0x138;
pub const ORDER_MODIFIER_SUMMARY: usize = 0x50;
pub const ORDER_POWER: usize = 0x2e8;
/// Whether any holy order in the database is available to `tag`:
/// `(database, tag) -> bool`.
pub const COUNTRY_HAS_HOLY_ORDERS: GameFunction<2> = GameFunction::at(0x7ef100);
/// Whether a subject's dependency type forbids its overlord from managing
/// holy orders in its states: `(subject_country) -> bool`.
pub const SUBJECT_BLOCKS_OVERLORD_ORDER: GameFunction<1> = GameFunction::at(0x2f1c90);
/// An order's cost to a country, in whole points: `(order, tag, 0) -> i32`.
pub const ORDER_COST: GameFunction<3> = GameFunction::at(0x7eff60);
/// Whether a state of a country's may take a holy order: `(state, tag,
/// text) -> bool`, writing the province view's lines (the owner, every
/// province of the state).
pub const MAY_ORDER_STATE: GameFunction<3> = GameFunction::at(0xac0350);
/// Whether an established holy order's founder and trigger still hold in
/// `state`: `(state) -> bool`.
pub const STATE_ORDER_ACTIVE: GameFunction<1> = GameFunction::at(0xabff60);
/// Whether `state`'s owner owns every province in the area, writing the
/// refusal line into `text` when non-null: `(state, text) -> bool`.
pub const STATE_ORDER_OWNS_ALL: GameFunction<2> = GameFunction::at(0xac0670);
/// The holy order established in a state (a pointer, null for none) and
/// the tag of the country that established it.
pub const STATE_ORDER: usize = 0x38;
pub const STATE_ORDER_FOUNDER: usize = 0x40;

/// The religions a country may take as its secondary one, as the religion
/// view lists them for its convert button: `(country, vector, 1) -> count`,
/// pushing each into a `std::vector` of pointers the game grows; none when
/// the country's religion has no secondary one.
pub const SECONDARY_CANDIDATES: GameFunction<3> = GameFunction::at(0x36dfa0);
/// The tokens of the convert command's religion and of its flag, yes for a
/// secondary religion, which the view's button sets so for the list above.
pub const RELIGION_TOKEN: u32 = 0x283e;
pub const SECONDARY_TOKEN: u32 = 0x327f;

/// A religion's gurus (Sikhism), the game's own array of pointers; a
/// guru's teachings, another; a teaching's key, a `std::string`, and the
/// kind of monarch power it costs (0 administrative, 1 diplomatic, 2
/// military), as the teaching lookup (`0xa7ff50`) and the select command's
/// check read them.
pub const RELIGION_GURUS: usize = 0x7e0;
pub const GURU_TEACHINGS: usize = 0x1a8;
/// A teaching's cost to a country, in whole points: `(teaching, country)
/// -> i32`.
pub const TEACHING_COST: GameFunction<2> = GameFunction::at(0x7dc7f0);

pub fn points() -> Vec<Point> {
    vec![
        Point::keep(0x7e691ausize, "48 8b 05 87 53 c4 01 48 85 c0", "personal deities database").uses(&[DEITIES]),
        Point::keep(0x7e6961usize, "48 89 7b 10 48 89 7b 18 48 89 7b 20", "personal deities' vector").uses(&[DEITY_LIST]),
        Point::keep(0xaae096usize, "48 83 c3 10", "personal deity key").uses(&[DEITY_KEY]),
        Point::keep(0x7e5cd0usize, "48 81 c1 b0 02 00 00", "personal deity potential").uses(&[DEITY_POTENTIAL + READER]),
        Point::keep(0x7e5c39usize, "48 81 c1 28 03 00 00", "personal deity trigger").uses(&[DEITY_TRIGGER + READER]),
        Point::keep(0x7e5766usize, "48 89 1d 23 a7 b5 01", "no deity").uses(&[NO_DEITY]),
        Point::keep(0x7faf40usize, "48 8d 05 31 db b2 01", "cults").uses(&[CULTS]),
        Point::keep(0x1b5ec79usize, "48 3b 1d 00 9e 7c 00", "cults' end").uses(&[CULTS + 8]),
        Point::keep(0x7fae40usize, "48 8d 05 49 03 c6 01", "no cult").uses(&[NO_CULT]),
        Point::keep(0xaae5a6usize, "48 83 c3 10", "cult key").uses(&[CULT_KEY]),
        Point::keep(0x7fad78usize, "48 81 c1 38 02 00 00", "cult allow").uses(&[CULT_ALLOW + READER]),
        Point::keep(HAS_DEITIES, "48 83 ec 28 80 b9 17 01 00 00 00 74 4a", "religion has deities"),
        Point::keep(HAS_CULTS, "48 83 ec 28 80 b9 18 01 00 00 00 74 4a", "religion has cults"),
        Point::keep(MAY_CHANGE_DEITY, "40 53 48 83 ec 40 48 8b da 48 8b 81 80 12 00 00 48 85 c0 74 55 48 83 78 78 00", "may change deity"),
        Point::keep(MAY_CHANGE_CULT, "40 53 48 83 ec 40 48 8b da 48 8b 81 80 12 00 00 48 85 c0 74 55 48 83 78 78 00", "may change cult"),
        // The deity command's execute, and the cult check: the country's
        // deity and cult.
        Point::keep(0x3d6c12usize, "48 8b 89 a0 0f 00 00", "country's personal deity").uses(&[Country::PERSONAL_DEITY]),
        Point::keep(0x3d78bausize, "48 8b 99 a8 0f 00 00", "country's cult").uses(&[Country::CULT]),
        // The church's aspects (`0x7f8270`) and the blessing check: the
        // religion's lists.
        Point::keep(0x7f82a5usize, "48 05 30 07 00 00", "religion's church aspects").uses(&[RELIGION_ASPECTS]),
        Point::keep(0x37adebusize, "48 8b 90 68 07 00 00 48 8b 88 60 07 00 00", "religion's blessings").uses(&[RELIGION_BLESSINGS]),
        // The church aspect command's execute: the country's church; the
        // add check: the aspect's cost against the church power, the slots.
        Point::keep(0xaae7c7usize, "48 8b b8 68 0f 00 00", "country's church").uses(&[Country::CHURCH]),
        Point::keep(0x7f8fe2usize, "8b 87 58 03 00 00 39 43 10", "aspect cost, church power").uses(&[ChurchAspect::COST, CHURCH_POWER]),
        Point::keep(0x7f8bf2usize, "48 8b 4b 28 48 8b 43 20", "church slots").uses(&[CHURCH_SLOTS]),
        Point::keep(0x7f8ed4usize, "4c 8b 05 05 fd c5 01", "no aspect").uses(&[NO_ASPECT]),
        // The blessing check: the country's blessings.
        Point::keep(0x37aef6usize, "48 8b bb 78 0f 00 00 48 2b bb 70 0f 00 00", "country's blessings").uses(&[Country::BLESSINGS]),
        Point::keep(MAY_ADD_ASPECT, "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20 55 41 54 41 55", "may add aspect"),
        Point::keep(MAY_CHANGE_ASPECTS, "48 89 5c 24 10 48 89 74 24 18 57 48 81 ec c0 00 00 00 48 8b", "may change aspects"),
        Point::keep(MAY_BLESS, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 40 48 8b 02 48 8b", "may take blessing"),
        // The reform command's check walks the country's reform groups and
        // their flags, then asks whom it would learn from.
        Point::keep(0x2af50dusize, "4c 8b 8e 50 14 00 00 48 8b be 58 14 00 00", "country's religious reforms").uses(&[Country::RELIGIOUS_REFORMS]),
        Point::keep(0x2af581usize, "80 7c 24 3f 00 74 1a", "reform sponsor's valid byte"),
        // Adding an idea that is a reform finds its group's entry and the
        // reform among the group's reforms.
        Point::keep(0x3321d1usize, "4d 8b 03 4c 3b 87 98 01 00 00 75 d7 33 d2 4d 8b 50 30", "religious reform group's reforms").uses(&[REFORM_GROUP_REFORMS]),
        // The reform's button: the spending's power from the group's
        // category, its data the reform's index.
        Point::keep(0x139d9bbusize, "48 8b 87 98 01 00 00 8b 88 70 05 00 00", "reform's power").uses(&[REFORM_GROUP_CATEGORY]),
        Point::keep(0x139da22usize, "8b 87 a0 01 00 00", "reform's index").uses(&[REFORM_INDEX]),
        Point::keep(0x139da14usize, "ba 1f 00 00 00", "religious reform's spending"),
        Point::keep(REFORM_SPONSOR, "4c 89 44 24 18 48 89 4c 24 08 53 55 56 57 41 54 41 55 41 56 41 57", "religious reform sponsor"),
        // Fervor: the effects' database and its list, as the getter and the
        // loader keep them; an effect's fields, as its constructor and its
        // cost method keep them; the country's fervor, as the toggle
        // command's execute and the toggle itself read it.
        Point::keep(0x73550ausize, "48 8b 05 0f 67 cf 01 48 85 c0", "fervor effects database").uses(&[FERVOR_EFFECTS]),
        Point::keep(0x7363c7usize, "48 8d 4f 10 48 8b 57 18", "fervor effects' list").uses(&[FERVOR_LIST]),
        Point::keep(0x735150usize, "48 8d 71 10", "fervor effect key").uses(&[FERVOR_KEY]),
        Point::keep(0x735146usize, "48 8d 05 eb 8f 57 01", "fervor effect class").uses(&[FERVOR_CLASS]),
        Point::keep(0x735030usize, "8b 41 5c c3", "fervor effect cost").uses(&[FERVOR_COST]),
        Point::keep(0x735237usize, "49 8d bf 10 02 00 00", "fervor effect potential").uses(&[FERVOR_POTENTIAL]),
        Point::keep(0xaadc6busize, "48 8b 89 60 0f 00 00", "country's fervor").uses(&[Country::FERVOR]),
        Point::keep(0x736f7busize, "48 8b 51 10", "fervor effects active").uses(&[FERVOR_ACTIVE]),
        Point::keep(0x736fb2usize, "01 4e 28", "fervor value").uses(&[FERVOR_VALUE]),
        Point::keep(HAS_FERVOR, "48 83 ec 28 80 b9 11 01 00 00 00 74 4a", "religion has fervor"),
        Point::keep(MAY_ENABLE_FERVOR, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55 41 54 41 55 41 56 41 57", "may enable fervor effect"),
        // Harmonization: the check's list of candidates, the religion's
        // group it compares, and what it reads of a harmonization going on;
        // the button names a religion by its number.
        Point::keep(HAS_HARMONY, "40 57 48 83 ec 20 80 3d 4f 10 8c 01 00 48 8b f9", "religion harmonizes"),
        Point::keep(HARMONY_CANDIDATES, "48 89 5c 24 08 44 88 4c 24 20 4c 89 44 24 18 55 56 57 41 54 41 55 41 56 41 57", "harmonization candidates"),
        Point::keep(0xab0bedusize, "48 c7 44 24 30 0a 00 00 00 48 8d 2d 43 fc 18 01", "harmonization candidates' list").uses(&[CANDIDATE_LIST]),
        Point::keep(0xab0c74usize, "49 8b 90 d8 00 00 00 48 39 90 d8 00 00 00", "religion's group").uses(&[RELIGION_GROUP]),
        Point::keep(0xe40641usize, "8b 46 70", "religion's number").uses(&[Religion::INDEX]),
        Point::keep(0xab0d04usize, "48 83 b8 40 10 00 00 00 75 0a 48 83 b8 48 10 00 00 00", "harmonizing now")
            .uses(&[Country::HARMONIZING, Country::HARMONIZING_GROUP]),
        // Icons: the religion's list, as the icon command's check reads it;
        // the icon's name, the icon commissioned, the authority and its cost,
        // as the check's lines read them.
        Point::keep(HAS_ICONS, "40 57 48 83 ec 20 80 3d bb 12 8c 01 00 48 8b f9", "religion has icons"),
        Point::keep(0xab17f5usize, "4c 8b 88 b8 07 00 00 48 8b 90 c0 07 00 00", "religion's icons").uses(&[RELIGION_ICONS]),
        Point::keep(0xa7aa40usize, "48 8d 8f 58 01 00 00", "icon key").uses(&[ICON_KEY]),
        Point::keep(0x404fa3usize, "4d 3b b7 90 0f 00 00", "icon commissioned").uses(&[Country::ICON]),
        Point::keep(0x405015usize, "8b 05 0d 8c f3 01 41 39 87 88 0f 00 00", "icon cost and patriarch authority")
            .uses(&[ICON_COST, Country::PATRIARCH_AUTHORITY]),
        Point::keep(
            MAY_COMMISSION_ICON,
            "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 55 41 54 41 55 41 56 41 57 48 8d ac 24 c0 fd ff ff",
            "may commission icon",
        ),
        Point::keep(MAY_CONSECRATE, "48 89 5c 24 10 48 89 4c 24 08 55 56 57 41 54 41 55 41 56 41 57 48 8d ac 24 60 fe ff ff", "may consecrate metropolitan"),
        // The patriarch command's check finds the province's state.
        Point::keep(0xab0ef9usize, "48 8b 8c 0a e0 02 00 00", "patriarch command's state"),
        // Islamic schools: the group's database, as the view's button reads
        // it; the schools and their keys, as the lookup reads them; the
        // school's group, as the invite command's check reads it; its two
        // triggers and the country's own school, as the willing-country
        // check reads them; the school block's keys, as its writer and
        // reader write and read them.
        Point::keep(0xfda005usize, "48 8b 81 a0 00 00 00", "religion group's schools").uses(&[GROUP_SCHOOLS]),
        Point::keep(0xdacfacusize, "48 63 41 2c", "schools' count").uses(&[SCHOOLS_COUNT]),
        Point::keep(0xdacfb9usize, "4c 8b 69 20", "schools' data").uses(&[SCHOOLS_DATA]),
        Point::keep(0xdacfd6usize, "48 81 c1 50 01 00 00", "school key").uses(&[SCHOOL_KEY]),
        Point::keep(0xab1ed1usize, "48 8b 81 70 01 00 00", "school's group").uses(&[SCHOOL_GROUP]),
        Point::keep(0xdaaf06usize, "48 8d 8e 80 01 00 00", "school's potential").uses(&[SCHOOL_POTENTIAL]),
        Point::keep(0xdaaf20usize, "48 8d 8e f8 01 00 00", "school's can invite").uses(&[SCHOOL_CAN]),
        Point::keep(0xdaad2busize, "49 39 88 b8 28 00 00", "country's school").uses(&[Country::SCHOOL]),
        Point::keep(MAY_INVITE, "48 89 5c 24 20 44 88 44 24 18 55 56 57 41 54 41 55 41 56 41 57 48 8d ac 24 40 ff ff ff", "may invite scholar"),
        Point::keep(0xab188fusize, "48 83 c3 18", "school block's group key").uses(&[GROUP_KEY]),
        Point::keep(0xab1915usize, "41 81 f8 88 29 00 00", "school block's group token"),
        Point::keep(0xab1c2eusize, "ba 24 37 00 00", "school block's school token"),
        // Holy orders: the database, as its getter keeps it; its list and a
        // node's order, as the lookup reads them; an order's trigger, as the
        // establish command's check reads it; its power and cost, as the
        // execute reads them; the state's order, as the check reads it.
        Point::keep(HOLY_ORDERS_DB, "48 89 5c 24 18 48 89 74 24 20 57 48 83 ec 20 48", "holy orders database getter"),
        Point::keep(0x7ee9bfusize, "48 8b 05 ea d2 c3 01", "holy orders database").uses(&[HOLY_ORDERS]),
        Point::keep(0x115955busize, "4c 8b 60 08 48 63 40 14", "holy orders array and count").uses(&[ORDERS_DATA, ORDERS_COUNT]),
        Point::keep(0x70fa13usize, "48 8b 43 20", "holy orders' list").uses(&[ORDERS_HEAD]),
        Point::keep(0x70fa1dusize, "48 8b 40 30", "holy order node's order").uses(&[ORDER_NODE_VALUE]),
        Point::keep(0x11584f9usize, "48 83 c2 10", "holy order key").uses(&[ORDER_KEY]),
        Point::keep(0x1157ab6usize, "48 8d 55 30", "holy order icon sprite").uses(&[ORDER_SPRITE]),
        Point::keep(0xab2abcusize, "48 8b b8 c8 00 00 00 48 63 80 d4 00 00 00", "holy order's trigger").uses(&[ORDER_TRIGGER + 8]),
        Point::keep(0x1157b11usize, "48 8d 8d 38 01 00 00", "holy order modifier set").uses(&[ORDER_MODIFIERS]),
        Point::keep(0x1157b39usize, "ff 50 50", "holy order modifier summary").uses(&[ORDER_MODIFIER_SUMMARY]),
        Point::keep(0xac08d3usize, "41 8b 95 e8 02 00 00", "holy order's power").uses(&[ORDER_POWER]),
        Point::keep(COUNTRY_HAS_HOLY_ORDERS, "48 89 54 24 10 57 48 83 ec 20 80 3d 23 0e b5 01", "country has holy orders available"),
        Point::keep(SUBJECT_BLOCKS_OVERLORD_ORDER, "48 83 ec 28 e8 57 5d 0e 00 48 85 c0 74 3d 80 b8", "subject blocks overlord holy order"),
        Point::keep(ORDER_COST, "48 89 5c 24 20 55 56 57 41 54 41 55 41 56 41 57 48 8d ac 24 e0 fe ff ff 48 81 ec 20 02 00 00", "holy order's cost"),
        Point::keep(0xab2b0dusize, "49 83 7e 38 00", "state's holy order").uses(&[STATE_ORDER]),
        Point::keep(0x1159544usize, "48 8b 58 40", "state holy order founder").uses(&[STATE_ORDER_FOUNDER]),
        Point::keep(STATE_ORDER_ACTIVE, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 55", "established holy order active in state"),
        Point::keep(STATE_ORDER_OWNS_ALL, "48 89 5c 24 08 57 48 83 ec 60 48 8b fa 48 8b d9", "state owner owns all area provinces for holy order"),
        Point::keep(
            MAY_ORDER_STATE,
            "48 89 5c 24 10 48 89 6c 24 18 48 89 74 24 20 57 48 83 ec 60 49 8b f8 48 8b da 48 8b e9",
            "may establish holy order in state",
        ),
        Point::keep(0xc0f69usize, "ba a9 2a 00 00", "holy order command's members"),
        // The secondary religion: the view's list, as its builder asks it;
        // the country's secondary religion, as the list reads it; the
        // convert command's keys, as its writer writes them.
        Point::keep(0xfeb879usize, "41 b0 01 48 8d 95 a0 01 00 00 48 8b 0c c8 e8 14 27 38 ff", "secondary religions' list"),
        Point::keep(SECONDARY_CANDIDATES, "48 89 5c 24 10 55 56 57 41 54 41 55 41 56 41 57 48 83 ec 50 45 0f b6 e8", "secondary religion candidates"),
        Point::keep(0x36dfe0usize, "49 8b 8e 38 0f 00 00", "country's secondary religion").uses(&[Country::SECONDARY_RELIGION]),
        Point::keep(0xaad702usize, "ba 3e 28 00 00", "convert command's religion"),
        Point::keep(0xaad725usize, "ba 7f 32 00 00", "convert command's secondary flag"),
        // The gurus' teachings: the religion's gurus, a guru's teachings and
        // a teaching's key, as the lookup reads them; its power, its cost
        // and the country's points, as the select command's check reads
        // them; the country's teachings, as its execute adds to them.
        Point::keep(0xa7ff6cusize, "4c 8b b9 e8 07 00 00", "religion's gurus").uses(&[RELIGION_GURUS + containers::ARRAY_DATA]),
        Point::keep(0xa7ff76usize, "48 63 81 f4 07 00 00", "religion's gurus' count").uses(&[RELIGION_GURUS + containers::ARRAY_COUNT]),
        Point::keep(0xa7ff95usize, "44 8b b7 bc 01 00 00", "guru's teachings' count").uses(&[GURU_TEACHINGS + containers::ARRAY_COUNT]),
        Point::keep(0xa7ffa9usize, "48 8b bf b0 01 00 00", "guru's teachings").uses(&[GURU_TEACHINGS + containers::ARRAY_DATA]),
        Point::keep(0xa7ffb6usize, "48 8d 8d 58 01 00 00", "teaching key").uses(&[GuruTeaching::KEY]),
        Point::keep(0xc3d4cusize, "48 63 80 78 01 00 00", "teaching's power").uses(&[GuruTeaching::POWER]),
        Point::keep(0xc3d5busize, "8b 9c 87 60 02 00 00", "country's points for a teaching").uses(&[Country::POWER]),
        Point::keep(TEACHING_COST, "40 53 48 83 ec 20 48 8b d9 48 8d 8a c0 28 00 00", "teaching's cost"),
        Point::keep(0xc3db8usize, "48 8d 8f a8 9a 00 00", "country's teachings").uses(&[Country::TEACHINGS]),
    ]
}

/// The refusals the framework words itself.
pub mod checks {
    use crate::{Fail, Status};

    /// Of a deity or a cult when the player's religion has none.
    pub fn not_of_religion(what: &str) -> Fail {
        Fail::new(Status::Rejected, format!("the player's religion has no {what}"))
    }

    /// The line for a cult not embraced while one is followed, which the
    /// game's check says without words.
    pub const CULT_FOLLOWED: &str = "A cult is followed until the monarch changes.";

    /// The lines for reforming the religion, which the game's check refuses
    /// without words: a reform not yet passed, and no one to learn from.
    pub const REFORMS_FIRST: &str = "Every religious reform must be passed first.";
    pub const NO_SPONSOR: &str = "There is no country to learn from: a European neighbor, or enough technology of our own, is needed.";

    /// The lines for a scholar no country sends, which the game's check
    /// says without words: the player's own school, and no other country
    /// following the school.
    pub const OWN_SCHOOL: &str = "This is our own school: its scholars are ours already.";
    pub const NO_FOLLOWER: &str = "No other country follows this school, to send its scholar.";

    /// The line for a state that has a holy order already, which the
    /// game's check says without words.
    pub const ORDER_THERE: &str = "A holy order is established in this state already.";
}

/// The deities, the game's no-deity left out.
pub fn deities(m: &Memory) -> GResult<Vec<usize>> {
    let none = m.ptr(m.at(NO_DEITY))?;
    match m.ptr(m.at(DEITIES))? {
        0 => Ok(Vec::new()),
        database => Ok(containers::pointers(m, database + DEITY_LIST, containers::MOST)?.into_iter().filter(|&d| d != none).collect()),
    }
}

/// The cults, the game's no-cult left out.
pub fn cults(m: &Memory) -> GResult<Vec<usize>> {
    let none = m.at(NO_CULT);
    Ok(containers::pointers(m, m.at(CULTS), containers::MOST)?.into_iter().filter(|&c| c != none).collect())
}

pub fn religion(m: &Memory, country: Country) -> GResult<Option<Religion>> {
    Ok(country.state_religion(m)?)
}

pub fn has(m: &Memory, function: GameFunction<1>, country: Country) -> GResult<bool> {
    match religion(m, country)? {
        None => Ok(false),
        Some(religion) => Ok(function.call(m, [religion.addr()])? & 0xff != 0),
    }
}

/// Whether the player may follow `deity` now, and why not: the regency, then
/// the deity's conditions that do not hold.
pub fn deity_choice(m: &Memory, country: Country, player: Tag, deity: usize) -> GResult<Choice> {
    let (may, mut reasons) = content::checked(m, |t| Ok(MAY_CHANGE_DEITY.call(m, [country.addr(), t])?))?;
    let allowed = conditions::holds(m, deity + DEITY_TRIGGER, player, 0)?;
    if !allowed {
        reasons.extend(conditions::failing(m, deity + DEITY_TRIGGER, player, 0)?);
    }
    Ok(if may && allowed { Choice::can(Vec::new()) } else { Choice::cannot(reasons, Vec::new()) })
}

/// Whether the player may embrace `cult` now, and why not: the regency or a
/// cult followed already, then the cult's conditions that do not hold.
pub fn cult_choice(m: &Memory, country: Country, player: Tag, cult: usize) -> GResult<Choice> {
    let (may, mut reasons) = content::checked(m, |t| Ok(MAY_CHANGE_CULT.call(m, [country.addr(), t])?))?;
    if !may && reasons.is_empty() {
        reasons.push(checks::CULT_FOLLOWED.to_string());
    }
    let allowed = conditions::holds(m, cult + CULT_ALLOW, player, 0)?;
    if !allowed {
        reasons.extend(conditions::failing(m, cult + CULT_ALLOW, player, 0)?);
    }
    Ok(if may && allowed { Choice::can(Vec::new()) } else { Choice::cannot(reasons, Vec::new()) })
}

/// The religions the country may take as its secondary one, as the view
/// lists them; none when its religion has no secondary one.
pub fn secondary_candidates(m: &Memory, country: Country) -> GResult<Vec<Religion>> {
    if religion(m, country)?.is_none() {
        return Ok(Vec::new());
    }
    let mut vector = [0usize; 3];
    SECONDARY_CANDIDATES.call(m, [country.addr(), vector.as_mut_ptr() as usize, 1])?;
    let read = (|| {
        let count = containers::span(vector[0], vector[1], 8, containers::MOST)?;
        (0..count).map(|i| m.ptr(vector[0] + i * 8)).collect::<Result<Vec<_>, _>>().map(|ptrs| ptrs.into_iter().filter_map(Religion::from_addr).collect())
    })();
    if vector[0] != 0 {
        eu4_harmony_core_native::game_heap::free_vector(m, vector)?;
    }
    Ok(read?)
}

/// The convert command for a secondary religion: the country, the
/// religion by its key and the flag, its keys the game's tokens' names.
pub fn secondary_text(m: &Memory, country: Tag, religion: Religion) -> GResult<String> {
    convert_text(m, country, religion, true)
}
pub fn convert_text(m: &Memory, country: Tag, religion: Religion, secondary: bool) -> GResult<String> {
    let name = |token: u32| crate::commands::type_name(m, token).ok_or_else(|| format!("no token {token:#x}"));
    Ok(write(
        "convert_to_religion",
        Block::new()
            .tag("country", country.letters())
            .word(&name(RELIGION_TOKEN)?, religion_key(m, religion)?)
            .word(&name(SECONDARY_TOKEN)?, if secondary { "yes" } else { "no" }),
    ))
}

/// The teachings of the country's religion's gurus, guru by guru, none for
/// a religion without gurus.
pub fn teachings(m: &Memory, country: Country) -> GResult<Vec<GuruTeaching>> {
    let Some(religion) = religion(m, country)? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for guru in containers::array(m, religion.addr() + RELIGION_GURUS, containers::MOST)? {
        for teaching in containers::array(m, guru + GURU_TEACHINGS, containers::MOST)? {
            if let Some(teaching) = GuruTeaching::from_addr(teaching) {
                out.push(teaching);
            }
        }
    }
    Ok(out)
}

pub fn teachings_taken(m: &Memory, country: Country) -> GResult<Vec<GuruTeaching>> {
    Ok(country.teachings().read(m, containers::MOST)?)
}

/// Whether the country may take `teaching` now, as the select command's
/// check asks: enough points of its kind; with its cost.
pub fn teaching_choice(m: &Memory, country: Country, teaching: GuruTeaching) -> GResult<Choice> {
    let power = match teaching.power(m)? {
        1 => PowerKind::Dip,
        2 => PowerKind::Mil,
        _ => PowerKind::Adm,
    };
    let points = TEACHING_COST.call(m, [teaching.addr(), country.addr()])? as i32;
    let cost = vec![Amount::new(power.resource(), f64::from(points))];
    let have = power::points_of(m, country.addr(), power)?;
    Ok(if have >= points { Choice::can(cost) } else { Choice::cannot(vec![format!("taking it takes {points} points, and the player has {have}")], cost) })
}

/// The Islamic schools of the country's religion's group, none for a group
/// with none.
pub fn schools(m: &Memory, country: Country) -> GResult<Vec<usize>> {
    let Some(religion) = religion(m, country)? else {
        return Ok(Vec::new());
    };
    let database = m.ptr(religion.read_at::<usize>(m, RELIGION_GROUP)? + GROUP_SCHOOLS)?;
    if database == 0 {
        return Ok(Vec::new());
    }
    let (data, count) = (m.ptr(database + SCHOOLS_DATA)?, m.i32(database + SCHOOLS_COUNT)?);
    let mut out = Vec::new();
    for i in 0..containers::bounded(count, containers::MOST)? {
        out.push(m.ptr(data + i * 8)?);
    }
    Ok(out)
}

/// Whether the player may invite a scholar of `school` now: the game's own
/// verdict, and when it says no, why: the player's own school, no other
/// country following it, or the school's lines that do not hold with the
/// first follower whose `potential_invite_scholar` holds, else with the
/// first follower.
pub fn school_choice(m: &Memory, player: Tag, country: Country, school: usize) -> GResult<Choice> {
    if MAY_INVITE.call(m, [school, player.0 as usize, 0])? & 0xff != 0 {
        return Ok(Choice::can(Vec::new()));
    }
    if country.school(m)? == school {
        return Ok(Choice::cannot(vec![checks::OWN_SCHOOL.to_string()], Vec::new()));
    }
    let mut followers = Vec::new();
    if let Some(manager) = CountryManager::current(m)? {
        for other in manager.array().read(m, 32768)? {
            if other != country && other.school(m)? == school && other.owned_count(m)? > 0 {
                followers.push(other.tag(m)?);
            }
        }
    }
    let Some(&first) = followers.first() else {
        return Ok(Choice::cannot(vec![checks::NO_FOLLOWER.to_string()], Vec::new()));
    };
    for &from in &followers {
        let (_from, mut scope) = conditions::Scope::with_country_from(m, player, from)?;
        if scope.check(school + SCHOOL_POTENTIAL)?.0 {
            let (_, reasons) = scope.check(school + SCHOOL_CAN)?;
            return Ok(Choice::cannot(reasons, Vec::new()));
        }
    }
    let (_from, mut scope) = conditions::Scope::with_country_from(m, player, first)?;
    Ok(Choice::cannot(scope.check(school + SCHOOL_POTENTIAL)?.1, Vec::new()))
}

/// The written form of the invite command: the country, then the school as
/// a block of its group's key and its own, its keys the game's tokens'
/// names.
pub fn scholar_text(m: &Memory, country: Tag, school: usize) -> GResult<String> {
    let name = |token: u32| crate::commands::type_name(m, token).ok_or_else(|| format!("no token {token:#x}"));
    let group = game_string::key(m, m.ptr(school + SCHOOL_GROUP)? + GROUP_KEY)?;
    let key = game_string::key(m, school + SCHOOL_KEY)?;
    Ok(write(
        "invite_scholar",
        Block::new().tag("country", country.letters()).block("school", Block::new().quoted(&name(GROUP_TOKEN)?, group).quoted(&name(SCHOOL_TOKEN)?, key)),
    ))
}

/// Every holy order the game has, by key, in the database's order.
pub fn holy_orders(m: &Memory) -> GResult<Vec<(String, usize)>> {
    let database = HOLY_ORDERS_DB.call(m, [])?;
    if database == 0 {
        return Ok(Vec::new());
    }
    let data = m.ptr(database + ORDERS_DATA)?;
    let count = containers::bounded(m.i32(database + ORDERS_COUNT)?, containers::MOST)?;
    if data == 0 || count == 0 {
        return Ok(Vec::new());
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let order = m.ptr(data + i * size_of::<usize>())?;
        if order != 0 {
            out.push((game_string::key(m, order + ORDER_KEY)?, order));
        }
    }
    Ok(out)
}

/// What an order costs the player, in its kind of monarch points.
fn order_cost(m: &Memory, player: Tag, order: usize) -> GResult<(PowerKind, i32)> {
    let power = match m.u32(order + ORDER_POWER)? {
        1 => PowerKind::Dip,
        2 => PowerKind::Mil,
        _ => PowerKind::Adm,
    };
    Ok((power, ORDER_COST.call(m, [order, player.0 as usize, 0])? as i32))
}

/// Whether the player may establish `order` at all now, before a state is
/// named: its trigger's lines that do not hold, and the points; with its
/// cost.
pub fn order_choice(m: &Memory, player: Tag, country: Country, order: usize) -> GResult<Choice> {
    let (power, points) = order_cost(m, player, order)?;
    let cost = vec![Amount::new(power.resource(), f64::from(points))];
    let mut reasons = Vec::new();
    let allowed = conditions::holds(m, order + ORDER_TRIGGER, player, 0)?;
    if !allowed {
        reasons.extend(conditions::failing(m, order + ORDER_TRIGGER, player, 0)?);
    }
    let have = power::points_of(m, country.addr(), power)?;
    if have < points {
        reasons.push(format!("establishing it takes {points} points, and the player has {have}"));
    }
    Ok(if allowed && have >= points { Choice::can(cost) } else { Choice::cannot(reasons, cost) })
}

/// The establish command: a province of the state, the order's key and the
/// country, in that order, as its members' writer writes them.
pub fn holy_order_text(country: Tag, province: u32, key: &str) -> String {
    write("establish_holy_order", Block::new().block("members", Block::new().word("dummy", province).quoted("dummy", key).tag("dummy", country.letters())))
}

/// Whether the country may commission `icon` now, with the view's lines, and
/// its cost in patriarch authority, in percent as the view writes it.
pub fn icon_choice(m: &Memory, country: Country, icon: usize) -> GResult<Choice> {
    let (may, reasons) = content::checked(m, |t| Ok(MAY_COMMISSION_ICON.call(m, [country.addr(), icon, t])?))?;
    let cost = vec![Amount::new(Resource::PatriarchAuthority, f64::from(m.i32(m.at(ICON_COST))?) / 10.0)];
    Ok(if may { Choice::can(cost) } else { Choice::cannot(reasons, cost) })
}

/// Whether a metropolitan may be consecrated in `state` now, with the
/// province view's lines.
pub fn consecrate_choice(m: &Memory, state: ProvinceState) -> GResult<Choice> {
    let (may, reasons) = content::checked(m, |t| Ok(MAY_CONSECRATE.call(m, [state.addr(), t])?))?;
    Ok(if may { Choice::can(Vec::new()) } else { Choice::cannot(reasons, Vec::new()) })
}

/// A religion's key, the name of its token.
pub fn religion_key(m: &Memory, religion: Religion) -> GResult<String> {
    let token = religion.token(m)?;
    Ok(crate::commands::type_name(m, token).ok_or_else(|| format!("no token {token:#x}"))?)
}

/// The religions the country may harmonize with now, as the game lists the
/// candidates: a religion of its own group as itself, another group as its
/// first religion, as the view's button names it, since harmonizing with
/// one of them harmonizes with the group.
pub fn harmony_candidates(m: &Memory, country: Country) -> GResult<Vec<Religion>> {
    // The game's small vector: its class, its data, its capacity and count,
    // then its storage, all in the framework's memory.
    let mut list = vec![0u64; 3 + MOST_CANDIDATES * CANDIDATE / 8];
    let base = list.as_mut_ptr() as usize;
    list[0] = m.at(CANDIDATE_LIST) as u64;
    list[1] = (base + 0x18) as u64;
    list[2] = MOST_CANDIDATES as u64;
    HARMONY_CANDIDATES.call(m, [country.addr(), base, 0, 0])?;
    if list[1] != (base + 0x18) as u64 {
        return Err("the game grew the harmonization candidates' list".to_string().into());
    }
    let count = (list[2] >> 32) as usize;
    let mut out = Vec::new();
    for i in 0..count.min(MOST_CANDIDATES) {
        let (religion, group) = (list[3 + i * 3] as usize, list[4 + i * 3] as usize);
        if let Some(religion) = Religion::from_addr(religion) {
            out.push(religion);
        } else if group != 0 {
            // As the view's button names a group: by its first religion.
            match m.ptr(group)? {
                0 => {}
                first => {
                    if let Some(religion) = Religion::from_addr(m.ptr(first)?) {
                        out.push(religion);
                    }
                }
            }
        }
    }
    Ok(out)
}

/// The religion the country is harmonizing with now, or the first of the
/// group: none while it harmonizes with none.
pub fn harmonizing(m: &Memory, country: Country) -> GResult<Option<Religion>> {
    if let Some(religion) = country.harmonizing(m)? {
        return Ok(Some(religion));
    }
    Ok(match country.harmonizing_group(m)? {
        0 => None,
        group => match m.ptr(group)? {
            0 => None,
            first => Religion::from_addr(m.ptr(first)?),
        },
    })
}

/// The country's fervor, while its religion uses fervor.
pub fn fervor(m: &Memory, country: Country) -> GResult<Option<usize>> {
    let fervor = country.fervor(m)?;
    Ok((fervor != 0 && has(m, HAS_FERVOR, country)?).then_some(fervor))
}

/// The fervor effects, in the database's order.
pub fn fervor_effects(m: &Memory) -> GResult<Vec<usize>> {
    match m.ptr(m.at(FERVOR_EFFECTS))? {
        0 => Ok(Vec::new()),
        database => {
            let class = m.at(FERVOR_CLASS);
            let effects = containers::pointers(m, database + FERVOR_LIST, containers::MOST)?;
            Ok(effects.into_iter().filter(|&e| m.ptr(e).is_ok_and(|vtable| vtable == class)).collect())
        }
    }
}

/// Whether the country may turn `effect` on now, with the view's lines, and
/// what it costs.
pub fn enable_choice(m: &Memory, fervor: usize, effect: usize) -> GResult<Choice> {
    let (may, reasons) = content::checked(m, |t| Ok(MAY_ENABLE_FERVOR.call(m, [fervor, effect, t])?))?;
    let cost = vec![Amount::new(Resource::Fervor, f64::from(m.i32(effect + FERVOR_COST)?))];
    Ok(if may { Choice::can(cost) } else { Choice::cannot(reasons, cost) })
}

/// The country's religious reforms, group by group, each in its group's
/// order.
pub fn reforms(m: &Memory, country: Country) -> GResult<Vec<Reform>> {
    let mut out = Vec::new();
    for entry in country.religious_reforms().read(m, containers::MOST)? {
        let group = entry.group(m)?;
        let flags = entry.passed().read(m, containers::MOST)?;
        for (n, reform) in containers::pointers(m, group + REFORM_GROUP_REFORMS, containers::MOST)?.into_iter().enumerate() {
            let passed = flags.get(n).copied().unwrap_or(0) != 0;
            out.push(Reform { key: game_string::key(m, reform + REFORM_KEY)?, group, index: m.i32(reform + REFORM_INDEX)?, passed });
        }
    }
    Ok(out)
}

/// The kind of monarch power a reform group's reforms are spent in.
pub fn reform_power(m: &Memory, group: usize) -> GResult<PowerKind> {
    Ok(match m.u32(group + REFORM_GROUP_CATEGORY)? {
        1 => PowerKind::Dip,
        2 => PowerKind::Mil,
        _ => PowerKind::Adm,
    })
}

/// Whether the player may pass `reform` now: the spending's check, which
/// asks the group's `can_buy_idea` and the points, and the conditions that
/// do not hold.
pub fn reform_choice(m: &Memory, country: Country, player: Tag, reform: &Reform) -> GResult<Choice> {
    let power = reform_power(m, reform.group)?;
    let mut spending = power::Spending::new(m, BUY_RELIGIOUS_REFORM, power, reform.index)?;
    let points = spending.cost(m, player)?;
    let cost = if points > 0 { vec![Amount::new(power.resource(), f64::from(points))] } else { Vec::new() };
    if spending.allowed(m, player)? {
        return Ok(Choice::can(cost));
    }
    let mut reasons = conditions::failing(m, reform.group + REFORM_GROUP_CAN_BUY, player, 0)?;
    let have = power::points_of(m, country.addr(), power)?;
    if have < points {
        reasons.push(format!("passing it takes {points} points, and the player has {have}"));
    }
    Ok(Choice::cannot(reasons, cost))
}

/// Whether the player may reform its religion now: every reform passed, and
/// someone to learn from, as the reform command's check asks.
pub fn reform_religion_choice(m: &Memory, country: Country, reforms: &[Reform]) -> GResult<Choice> {
    let mut reasons = Vec::new();
    if reforms.iter().any(|r| !r.passed) {
        reasons.push(checks::REFORMS_FIRST.to_string());
    }
    // The game writes a tag and a level here, as into the check's own stack.
    let mut sponsor = [0u8; 8];
    let mut level = 0i32;
    REFORM_SPONSOR.call(m, [country.addr(), sponsor.as_mut_ptr() as usize, &mut level as *mut i32 as usize])?;
    if sponsor[7] == 0 {
        reasons.push(checks::NO_SPONSOR.to_string());
    }
    Ok(if reasons.is_empty() { Choice::can(Vec::new()) } else { Choice::cannot(reasons, Vec::new()) })
}

/// One of the religion's lists of aspects, none without a religion.
pub fn religion_list(m: &Memory, country: Country, list: usize) -> GResult<Vec<usize>> {
    match religion(m, country)? {
        None => Ok(Vec::new()),
        Some(religion) => Ok(containers::pointers(m, religion.addr() + list, containers::MOST)?),
    }
}

/// One of the religion's lists of aspects, none without a religion.
pub fn religion_aspects(m: &Memory, country: Country, list: usize) -> GResult<Vec<ChurchAspect>> {
    Ok(religion_list(m, country, list)?.into_iter().filter_map(ChurchAspect::from_addr).collect())
}

/// The country's church, while its religion has church aspects to choose
/// among.
pub fn church(m: &Memory, country: Country) -> GResult<Option<usize>> {
    let church = country.church(m)?;
    Ok((church != 0 && !religion_list(m, country, RELIGION_ASPECTS)?.is_empty()).then_some(church))
}

/// The aspects the church has chosen, its free slots left out.
pub fn slots(m: &Memory, church: usize) -> GResult<Vec<ChurchAspect>> {
    let none = m.ptr(m.at(NO_ASPECT))?;
    Ok(containers::pointers(m, church + CHURCH_SLOTS, containers::MOST)?.into_iter().filter(|&a| a != none).filter_map(ChurchAspect::from_addr).collect())
}

/// An aspect's cost, in church power.
pub fn aspect_cost(m: &Memory, aspect: ChurchAspect) -> GResult<Vec<Amount>> {
    Ok(vec![Amount::new(Resource::ChurchPower, f64::from(aspect.cost(m)?) / 1000.0)])
}

/// Whether the church may take `aspect` into a free slot now, with the
/// church's lines, and its cost.
pub fn add_choice(m: &Memory, church: usize, aspect: ChurchAspect) -> GResult<Choice> {
    let (may, reasons) = content::checked(m, |t| Ok(MAY_ADD_ASPECT.call(m, [church, aspect.addr(), t])?))?;
    let cost = aspect_cost(m, aspect)?;
    Ok(if may { Choice::can(cost) } else { Choice::cannot(reasons, cost) })
}

/// Whether the church may give up one of its aspects now.
pub fn remove_choice(m: &Memory, church: usize) -> GResult<Choice> {
    let (may, reasons) = content::checked(m, |t| Ok(MAY_CHANGE_ASPECTS.call(m, [church, t])?))?;
    Ok(if may { Choice::can(Vec::new()) } else { Choice::cannot(reasons, Vec::new()) })
}

/// Whether the country may take `blessing` now, with the game's lines.
pub fn blessing_choice(m: &Memory, country: Country, blessing: ChurchAspect) -> GResult<Choice> {
    let (may, reasons) = content::checked(m, |t| Ok(MAY_BLESS.call(m, [country.addr(), blessing.addr(), t])?))?;
    Ok(if may { Choice::can(Vec::new()) } else { Choice::cannot(reasons, Vec::new()) })
}

/// The commands the view's buttons post: the deity or the cult by its key
/// and the country.
pub fn deity_text(country: Tag, deity: &str) -> String {
    write("personal_deity", Block::new().quoted("personal_deity", deity).tag("country", country.letters()))
}

pub fn cult_text(country: Tag, cult: &str) -> String {
    write("fetishist_cult", Block::new().tag("country", country.letters()).quoted("fetishist_cult", cult))
}

/// The church aspect command, for `aspect` and the operation; with no
/// slot, which the game then finds itself (a free one to add to, the
/// aspect's own to remove).
pub fn aspect_text(country: Tag, aspect: &str, operation: u8) -> String {
    write("change_church_aspect", Block::new().quoted("aspect", aspect).tag("country", country.letters()).word("operation", operation))
}

pub fn blessing_text(country: Tag, blessing: &str) -> String {
    write("change_blessing", Block::new().quoted("aspect", blessing).tag("country", country.letters()))
}

/// The spending that passes a reform: the reform by its index in the
/// reforms' database, in its group's kind of power.
pub fn reform_text(country: Tag, index: i32, power: PowerKind) -> String {
    power::written(country.letters(), BUY_RELIGIOUS_REFORM, power, index)
}

pub fn reform_religion_text(country: Tag) -> String {
    write("reform_religion_command", Block::new().tag("country", country.letters()))
}

/// The fervor command, which turns the effect `key` on, or off when it is
/// on: its writer writes the effect by its key, and its reader looks the
/// key up.
pub fn fervor_text(country: Tag, key: &str) -> String {
    write("toggle_fervor_effect", Block::new().tag("country", country.letters()).word("effect", key))
}

/// The icon command: the icon by its place in the religion's icons.
pub fn icon_text(country: Tag, icon: usize) -> String {
    write("commission_icon", Block::new().tag("country", country.letters()).word("icon", icon))
}

/// The patriarch command: a province of the state.
pub fn consecrate_text(country: Tag, province: u32) -> String {
    write("consecrate_patriarch_command", Block::new().tag("country", country.letters()).word("province", province))
}

/// The harmonize command: a religion by its number, or −1 to stop.
pub fn harmonize_text(country: Tag, religion: i32) -> String {
    write("harmonize_with_religion", Block::new().tag("country", country.letters()).word("religion", religion))
}
