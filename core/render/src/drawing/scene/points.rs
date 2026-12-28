pub(super) const SIEGE_CHANCE: usize = 0x2422b0;
pub(super) const PENDING_MARKERS: usize = 0x80;
pub(super) const SIEGE_PERIOD: usize = 0x242340;
pub(super) const SIEGE_SHORTAGE: usize = 0x23c910;
pub(super) use eu4_harmony_core_native::objects::campaign::functions::RELATION_AT_WAR as LOOTABLE;
pub(super) const LOOT_VALUE: usize = 0x9fcbe0;
pub(super) const LEADER_STARS: usize = 0x862920;
pub(super) const COMBAT_TERRAIN: usize = 0xa147b0;
pub(super) const IN_FORT_RANGE: usize = 0xa27460;
pub(super) const CENTER_IMAGE: usize = 0x1223160;
pub(super) const FLEET_SHELTER: usize = 0x91a7c0;
pub(super) const FLEET_REPAIR: usize = 0x9096a0;
pub(super) const FLIP_DAYS: usize = 0x233f190;
pub(super) const OBJECTIVE: usize = 0xa20a70;
pub(super) const PREDICT_BATTLE: usize = 0x1227b10;
pub(super) const DEPOT: usize = 0xaee2f0;
pub(super) const ENVOY_PATH: usize = 0x1092660;
pub(super) const NAVAL_ENVOY: usize = 0x1094340;
pub(super) const CONSTRUCTION_NAME: usize = 0x1320820;
pub(super) const REFORMATION_NAME: usize = 0x1321450;
pub(super) const DEVASTATION_SMOKE: usize = 0x1321810;
pub(super) const APPEND_POSITIONED: usize = 0x1329300;
pub(super) const FIND_DIRECT: usize = 0x1329400;
pub(super) const UPDATE_AMBIENT: usize = 0x10a8180;
pub(super) const SET_MARKER_BIT: usize = 0x10afea0;
pub(super) const CREATE_ENTITY: usize = 0x14fa340;
pub(super) const DESTROY_ENTITY: usize = 0x14f0c90;
pub(super) const SHOW_ENTITY: usize = 0x14fc550;
pub(super) const SET_TRANSFORM: usize = 0x14fb200;
pub(super) const UPDATE_WORLD_TRANSFORM: usize = 0x14f2f70;
pub(super) const ANIMATION_NAME: usize = 0x158b590;
pub(super) const PLAY_ANIMATION: usize = 0x14fbc80;
pub(super) const BATTLE_PHASE: usize = 0x14c7010;
pub(super) const APPEND_ENTITY: usize = 0xe8dc0;
pub(super) const CLEAR_DIRECT: usize = 0x13290d0;
pub(super) const REMOVE_INACTIVE: usize = 0x13290f0;
pub(super) const APPEND_TERRAIN: usize = 0x13291e0;
pub(super) const HEIGHT: usize = 0x8905b0;
pub(super) const CULTURES: usize = 0x7dc140;
pub(super) const FIND_CULTURE: usize = eu4_harmony_core_native::objects::campaign::functions::FIND_NAMED_ENTRY.rva();
pub(super) const PORT_NAME: usize = 0x13203d0;
pub(super) const CULTURAL_NAME: usize = 0x131f9f0;
pub(super) const BUILDING_NAME: usize = 0x13205e0;
pub(super) const SIEGE_STRENGTH: usize = 0x23ca20;
pub(super) const DEVELOPMENT: usize = 0xa0d180;
pub(super) const TAX: usize = 0xa0d6b0;
pub(super) const PRODUCTION: usize = 0xa0dff0;
pub(super) const MANPOWER: usize = 0xa0db50;
pub(super) const INIT_CONSTRUCTIONS: usize = 0x6fb5a0;
pub(super) const CONSTRUCTIONS: usize = 0xa21a30;
pub(super) const DROP_CONSTRUCTIONS: usize = 0x1416d0;
pub(super) const HOUSE: usize = 0x131f8b0;
pub(super) const RELATIONSHIP: usize = 0x99fc0;
pub(super) const UNIT_MODEL: usize = 0x131ecd0;
pub(super) const NAVAL_SCALE: usize = 0x233ea80;
pub(super) const FACING: usize = 0x14490d0;
pub(super) const LAND_ENVOY: usize = 0x10940b0;
pub(super) const LAND_CARAVAN: usize = 0x13f73a0;
pub(super) const NAVAL_CARAVAN: usize = 0x13f7590;
pub(super) const SPLINE: usize = 0x1094f10;
pub(super) const TRADE_RANGE: usize = 0x3755e0;
pub(super) const CAPITAL_OFFSET: usize = 0x233ea58;
pub(super) const TRAVEL_SPEED: usize = 0x233ea1c;
pub(super) const TURN_SPEED: usize = 0x233ea20;
pub(super) const CITY_SCALE: usize = 0x233ea74;
pub(super) const TRADE_NODES: usize = 0x233e808;
pub(super) const EMPTY_RECORD: usize = 0x2458dc0;
pub(super) const COIN_X: usize = 0x1d76cc8;
pub(super) const COIN_Z: usize = 0x1d76ca8;
pub(super) const TEXT_CLASS: usize = 0x1d99da8;
pub(super) const FLOATING_TEXT_VIEW_LISTS: usize = 0x2368060;
use eu4_harmony_core_native::points::Point;
pub(in crate::drawing) fn points() -> Vec<Point> {
    let mut points = super::map_icons::badges::points();
    points.extend([
        Point::keep(0x10a7b20, "48 8b 86 80 00 00 00 48 63 04 b8 48 8d 0c 80 48 c1 e1 0a 48 03 4e 70 e8 64 20 28 00", "Reset each queued province marker").uses(&[PENDING_MARKERS]),
        Point::keep(0x10a7b3e, "48 8b 8e 80 00 00 00 48 8b 86 88 00 00 00 48 2b c1 48 c1 f8 02 3b f8 7c c9 48 89 8e 88 00 00 00", "Clear the pending marker vector").uses(&[PENDING_MARKERS, PENDING_MARKERS + 8]),
        Point::keep(0x1332327, "41 0f b6 84 24 03 02 00 00", "retreat state"),
        Point::keep(0x1332337, "41 0f b6 84 24 04 02 00 00", "shattered retreat"),
        Point::keep(0x1332352, "41 0f b6 84 24 01 02 00 00", "forced march"),
        Point::keep(0x1332362, "41 0f b6 84 24 0d 02 00 00", "transport link"),
        Point::keep(0x1332372, "41 8b 8c 24 10 01 00 00", "unit movement"),
        Point::keep(0x1335080, "48 8b 5a 50", "battle side modifiers"),
        Point::keep(0x1335092, "0f be 4b 44", "combat modifier frame"),
        Point::keep(0x1335096, "48 8b 5b 50", "next combat modifier"),
        Point::keep(0x1337125, "4d 8b b5 60 09 00 00", "center of trade"),
        Point::keep(0x133231a, "41 83 bc 24 38 01 00 00 00", "unit attrition"),
        Point::keep(0x13323a3, "41 8b 84 24 30 01 00 00", "movement progress"),
        Point::keep(0x133424e, "41 83 7e 60 00", "wall breach"),
        Point::keep(0x13324a5, "80 b8 81 02 00 00 00", "fleet status"),
        Point::keep(0x13324de, "80 b8 48 02 00 00 00", "attached army"),
        Point::keep(0x13350b9, "83 be 2c 01 00 00 00", "naval combat modifier"),
        Point::keep(0x132b1e1, "49 83 b8 38 08 00 00 00", "conversion target"),
        Point::keep(0x132b1eb, "41 f6 80 59 09 00 00 01", "conversion center"),
        Point::keep(0x132f4ec, "f7 ae 30 08 00 00", "conversion progress"),
        Point::keep(0x132f335, "4c 8b be 40 08 00 00", "conversion source"),
        Point::keep(0x132f3e9, "4d 8b 6f 28", "center religion"),
        Point::keep(0x132f583, "41 8b 95 70 05 00 00", "religion frame"),
        Point::keep(0x132fb9d, "8b 98 9c 01 00 00", "trade wind rotation"),
        Point::keep(0x1329db6, "f6 81 29 02 00 00 08", "wasteland flag"),
        Point::keep(0x132ea5f, "8b 57 78", "trade good sprite"),
        Point::keep(0x132a4c3, "4c 8b 40 40", "province area"),
        Point::keep(0x132a4d7, "48 8b 88 88 1c 00 00", "area manager"),
        Point::keep(0x132a4de, "49 63 40 10", "area index"),
        Point::keep(0x132a4e9, "48 8b 51 18", "area records"),
        Point::keep(0x132a507, "49 8b 5c 10 28", "supply depots"),
        Point::keep(0x132a50c, "49 63 44 10 34", "supply depot count"),
        Point::keep(0x132a51e, "48 3b 73 10", "supply depot province"),
        Point::keep(0x132a53f, "48 8b 53 1c", "supply depot owner"),
        Point::keep(0x132a533, "48 8b 87 88 1b 00 00", "allied countries"),
        Point::keep(0x132a568, "48 83 c3 28", "supply depot stride"),
        Point::keep(0x132b308, "48 8b b1 b8 28 00 00", "religious school"),
        Point::keep(0x132b315, "ff 90 88 00 00 00", "school validity"),
        Point::keep(0x132f87c, "49 8d 96 10 01 00 00", "school sprite"),
        Point::keep(0x132a8eb, "49 83 b8 70 09 00 00 00", "minority expulsion colony"),
        Point::keep(0x132a9d3, "48 63 8f f8 03 00 00", "expulsion progress"),
        Point::keep(0x132a8dd, "41 f6 80 58 09 00 00 10", "minority expulsion flag"),
        Point::keep(0x132dbae, "48 83 ba 48 08 00 00 00", "province cardinal"),
        Point::keep(0x132dc96, "48 8b 41 10", "revolution targets"),
        Point::keep(0x132dc9a, "48 63 49 1c", "revolution target count"),
        Point::keep(0x132dcb3, "48 8b 51 10", "revolution target province"),
        Point::keep(0x132ddc0, "48 8b 85 d0 09 00 00", "imperial modifiers"),
        Point::keep(0x132b085, "49 83 b8 80 03 00 00 00", "province battle"),
        Point::keep(0x122dede, "48 63 87 c8 08 00 00", "province loot"),
        Point::keep(0x132843e, "83 bf e8 08 00 00 00", "fort flip progress"),
        Point::keep(0x132b408, "4c 8b 88 88 22 00 00", "institution birthplaces"),
        Point::keep(0x132acc2, "80 be d8 2d 00 00 00", "fort marker flag"),
        Point::keep(0x12270be, "48 39 b1 f8 00 00 00 75 26 48 8b 91 d0 00 00 00 48 8b 89 e8 00 00 00 e8 f6 04 80 ff", "army return province under fort control"),
        Point::keep(0x132ae1b, "8b 48 2c 8b 46 20 3b c8 41 0f 94 c7", "hovered fort province"),
        Point::keep(0x132ae30, "39 86 ec 08 00 00", "fort control origin"),
        Point::keep(0x132ac4b, "4d 8b a7 30 1a 00 00 49 8b dc 45 32 ed 49 3b dc 72 26 49 3b 9f 38 1a 00 00", "countries sharing fort control"),
        Point::keep(0x132ad50, "48 8b 80 c0 1b 00 00", "war allies for fort visibility"),
        Point::keep(0x132adf4, "f2 41 0f 10 84 24 10 05 00 00", "fort position"),
        Point::keep(0x13374d6, "80 7b 4b 00", "hidden province modifier"),
        Point::keep(0x13374e1, "49 8b 46 08 48 83 c0 18", "trade center modifier set"),
        Point::keep(0x10a72c4, "4d 8d 8e c8 00 00 00", "route anchor"),
        Point::keep(0x132bb9f, "48 2b 82 f0 02 00 00", "province modifier list"),
        Point::keep(0x132bb98, "48 8b 82 f8 02 00 00", "province modifier list end"),
        Point::keep(0x132bbf1, "f2 0f 10 87 14 04 00 00", "node position"),
        Point::keep(0x132bbf9, "8b 87 1c 04 00 00", "node altitude"),
        Point::keep(0x132b6f9, "49 8b 80 e8 00 00 00", "province trade node"),
        Point::keep(0x132bb3a, "39 83 dc 00 00 00", "node home province"),
        Point::keep(0xa412c2, "0f bf 41 7c", "map center horizontal coordinate"),
        Point::keep(0xa412b4, "0f bf 41 7e", "map center vertical coordinate"),
        Point::keep(0x133669b, "41 2b 9e bc 00 00 00", "outgoing trade"),
        Point::keep(0x1336c25, "49 63 48 4c", "trade power"),
        Point::keep(0x1336c29, "49 63 40 44", "trade power factor"),
        Point::keep(0x1336c53, "41 8b 40 54", "transferred trade power"),
        Point::keep(0x1336c57, "41 2b 40 50", "ceded trade power"),
        Point::keep(0x1332523, "48 8d 88 40 02 00 00", "embarkation end"),
        Point::keep(0x1332552, "48 8d 88 44 02 00 00", "embarkation start"),
        Point::keep(0x133299e, "44 8b 47 5c", "siege modifier"),
        Point::keep(0x13329db, "6b 47 38 64", "siege phase elapsed"),
        Point::keep(0x13350c2, "48 8b 4d 30", "combat province"),
        Point::keep(SIEGE_CHANCE, "48 8b 41 30 4c 8b ca 80 b8 f4 08 00 00 02", "siege success chance"),
        Point::keep(SIEGE_PERIOD, "40 55 53 56 57 41 54 41 55 41 56 41 57", "siege phase length"),
        Point::keep(SIEGE_SHORTAGE, "48 89 5c 24 10 57 48 83 ec 20 48 8b f9", "insufficient besiegers"),
        Point::keep(LOOTABLE, "48 8b 01 48 8b 51 10 48 c1 ea 20 48 8b 48 50", "check whether the countries are at war"),
        Point::keep(LOOT_VALUE, "48 8b c4 48 89 58 08 48 89 68 10 4c 89 40 18", "available loot before depletion"),
        Point::keep(LEADER_STARS, "48 83 ec 28 48 8d 54 24 38 e8 02 ff ff ff", "leader rank on the map"),
        Point::keep(COMBAT_TERRAIN, "48 8b 51 28 48 8b 42 30 80 b8 09 01 00 00 00", "combat terrain"),
        Point::keep(IN_FORT_RANGE, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "check neighboring forts"),
        Point::keep(CENTER_IMAGE, "48 8b c4 48 89 58 08 48 89 70 10 57 48 81 ec a0 00 00 00", "center of trade sprite"),
        Point::keep(FLEET_SHELTER, "48 89 74 24 10 57 48 83 ec 20 48 8b 02 48 8b f1", "fleet shelter"),
        Point::keep(FLEET_REPAIR, "48 89 5c 24 18 55 56 57 41 54 41 55 41 56 41 57", "fleet repairs"),
        Point::keep(0x10a6d1f,"48 8b 05 c2 50 38 01 49 8b d9 0f 28 f2 0f b6 88 47 01 00 00 48 8b 05 16 52 38 01 48 8b 90 48 03 00 00 48 8b 42 28 38 88 a0 00 00 00 74 06 88 88 a0 00 00 00","copy the graphics setting before placing markers"),
        Point::keep(0x132fbc5,"f3 0f 11 88 d8 01 00 00 48 8b 88 68 01 00 00 48 8b 01 ff 90 f0 00 00 00","rotate the wind sprite"),
        Point::keep(0x1330417,"69 0d 6f ed 00 01 e8 03 00 00","fort conversion interval").uses(&[FLIP_DAYS]),
        Point::keep(OBJECTIVE,"48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20","read a province objective"),
        Point::keep(PREDICT_BATTLE,"4c 89 4c 24 20 4c 89 44 24 18 48 89 54 24 10","predict a battle"),
        Point::keep(DEPOT,"48 89 5c 24 10 4c 8b 42 20 48 8b da 4c 8b 59 1c","supply depot eligibility"),
        Point::keep(UPDATE_AMBIENT, "48 8b c4 55 53 56 57 41 54 41 55 41 56", "Update ambient objects"),
        Point::keep(SET_MARKER_BIT, "48 83 ec 28 45 0f b6 d0 4c 8b c9 48 83 fa 07", "Set marker activity bit"),
        Point::keep(0x13218c6, "48 81 c1 f8 13 00 00 45 33 c0 41 8d 50 06 e8 e7 70 0f ff", "Consume a forced province marker update"),
        Point::keep(CREATE_ENTITY, "44 89 44 24 18 89 54 24 10 48 89 4c 24 08", "Create map entity"),
        Point::keep(DESTROY_ENTITY, "48 89 4c 24 08 53 55 56 57 41 54 41 55", "Destroy entity"),
        Point::keep(SHOW_ENTITY, "48 89 6c 24 10 48 89 74 24 18 57 48 83 ec 20", "Set entity visibility"),
        Point::keep(SET_TRANSFORM, "40 55 53 56 57 48 8d ac 24 78 ff ff ff", "Set entity transform"),
        Point::keep(
            UPDATE_WORLD_TRANSFORM,
            "48 89 5c 24 18 48 89 74 24 20 55 57 41 54 41 56 41 57",
            "Update entity and child attachment transforms",
        ),
        Point::keep(ANIMATION_NAME, "40 53 48 83 ec 40 66 0f 6f 05 f2 66 83 00", "Resolve animation name"),
        Point::keep(PLAY_ANIMATION, "40 53 48 83 ec 20 48 8b 01 4c 8b da", "Play an entity animation"),
        Point::keep(BATTLE_PHASE, "40 53 48 83 ec 20 48 8b da e8 92 01 00 00", "Read combat animation phase"),
        Point::keep(APPEND_ENTITY, "4c 8b c2 48 8b 51 08 48 3b 51 10 74 0c", "Append a city entity"),
        Point::keep(CLEAR_DIRECT, "48 8b 91 90 02 00 00 48 8b 81 88 02 00 00", "Clear direct graphics activity"),
        Point::keep(REMOVE_INACTIVE, "48 89 5c 24 20 55 48 83 ec 20 48 8b 99 90 02 00 00", "Remove inactive direct graphics"),
        Point::keep(FIND_DIRECT, "48 89 5c 24 08 4c 8b 91 88 02 00 00", "Match direct graphic index"),
        Point::keep(APPEND_TERRAIN, "40 53 48 83 ec 60 33 c0 4c 89 44 24 38", "Append terrain-aligned graphics"),
        Point::keep(APPEND_POSITIONED, "40 53 48 83 ec 50 f3 0f 10 94 24 88 00 00 00", "Append positioned graphics"),
        Point::keep(HEIGHT, "4c 8b c1 0f 28 e1 f3 0f 59 61 54 0f 28 ea", "Sample map height"),
        Point::keep(CULTURES, "48 89 5c 24 10 57 48 83 ec 20 48 8b 05 47 fb c4 01", "Get graphical cultures"),
        Point::keep(PORT_NAME, "40 55 53 56 57 41 54 41 56 41 57 48 8d 6c 24 d9", "Resolve port name"),
        Point::keep(CULTURAL_NAME, "48 89 5c 24 18 48 89 74 24 20 48 89 4c 24 08", "Resolve cultural name"),
        Point::keep(REFORMATION_NAME, "48 89 5c 24 10 48 89 4c 24 08 57 48 83 ec 30", "Resolve reformation name"),
        Point::keep(BUILDING_NAME, "48 89 5c 24 08 48 89 74 24 10 4c 89 74 24 18", "Resolve fort or manufactory name"),
        Point::keep(CONSTRUCTION_NAME, "48 89 5c 24 10 48 89 74 24 18 48 89 4c 24 08", "Resolve construction name"),
        Point::keep(DEVASTATION_SMOKE, "48 63 01 4c 8d 05 4e 52 00 01 48 69 d0 e8 03 00 00", "Resolve devastation smoke"),
        Point::keep(SIEGE_STRENGTH, "48 8b 41 20 48 8b 90 00 01 00 00 48 8b 88 08 01 00 00", "Read siege strength"),
        Point::keep(DEVELOPMENT, "48 89 5c 24 08 55 56 57 41 54 41 55", "Read city development"),
        Point::keep(TAX, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18", "Read tax development"),
        Point::keep(PRODUCTION, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18", "Read production development"),
        Point::keep(MANPOWER, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18", "Read manpower development"),
        Point::keep(INIT_CONSTRUCTIONS, "48 8d 05 19 29 54 01 48 c7 41 10 08 00 00 00", "Initialize construction vector"),
        Point::keep(CONSTRUCTIONS, "40 53 55 56 57 41 54 41 55 41 57 48 83 ec 40", "Enumerate constructions"),
        Point::keep(DROP_CONSTRUCTIONS, "40 53 48 83 ec 20 48 8b d9 c7 41 14 00 00 00 00", "Destroy construction vector"),
        Point::keep(HOUSE, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "Select a house from a graphical culture"),
        Point::keep(RELATIONSHIP, "4c 8b 41 50 48 63 49 5c 48 c1 e1 04", "Check country relationship"),
        Point::keep(UNIT_MODEL, "48 89 54 24 10 48 89 4c 24 08 55 53", "Resolve unit definition"),
        Point::keep(FACING, "40 53 48 83 ec 20 48 8b d9 48 8b 09", "Read unit facing"),
        Point::keep(LAND_ENVOY, "48 8b c4 48 89 58 08 48 89 68 10 44 88 40 18", "Resolve land envoy"),
        Point::keep(NAVAL_ENVOY, "48 8b c4 48 89 58 08 48 89 68 10 44 88 40 18", "Resolve naval envoy"),
        Point::keep(LAND_CARAVAN, "48 89 5c 24 10 48 89 6c 24 18 48 89 74 24 20", "Resolve land caravan"),
        Point::keep(NAVAL_CARAVAN, "48 89 5c 24 10 48 89 6c 24 18 48 89 74 24 20", "Resolve naval caravan"),
        Point::keep(ENVOY_PATH, "48 8b c4 48 89 58 18 55 56 57 41 54", "Construct envoy path and spline"),
        Point::keep(SPLINE, "48 89 5c 24 08 55 48 8d ac 24 70 ff ff ff", "Sample a travel spline"),
        Point::keep(TRADE_RANGE, "4c 8b 52 70 4c 8b d9 48 8b 42 68 0f 1f 44 00 00", "Check trade node range"),
        Point::keep(0x6e9896usize, "48 8b 81 30 03 00 00 4c 8b 80 60 03 00 00", "Idler application and map"),
        Point::keep(0x13218d9usize, "48 8b 8b 00 1e 00 00", "World idler"),
        Point::keep(0x1321a27usize, "8b 41 2c", "Idler map mode"),
        Point::keep(0x1321936usize, "0f b6 8b 84 74 00 00", "World active"),
        Point::keep(0x22526ausize, "80 b8 85 74 00 00 00", "World clearing"),
        Point::keep(0x132194busize, "45 0f b6 85 59 09 00 00 41 f6 c0 20", "Province visibility bits"),
        Point::keep(0x13219a6usize, "49 8b 85 e0 05 00 00 83 e1 1f", "Discovery bit table"),
        Point::keep(0x13219ecusize, "49 8b bd 68 04 00 00", "Province owner"),
        Point::keep(0x1321a45usize, "48 8b 82 90 18 00 00", "Graphical culture"),
        Point::keep(0x1321bfausize, "49 83 bd 88 03 00 00 00 0f 95 45 f0", "Province siege"),
        Point::keep(0x1321c16usize, "49 8b 85 40 08 00 00 48 85 c0 74 0d 48 8b 40 10 80 78 28 00", "Religious center"),
        Point::keep(0x1321c2fusize, "49 8b 45 28 0f b6 b0 28 02 00 00", "Province shape and terrain"),
        Point::keep(0x1321d31usize, "8b 45 54 89 45 a0", "Construction count"),
        Point::keep(0x1322194usize, "48 63 45 54 48 8b 4d 48 48 8d 14 c1", "Construction vector storage"),
        Point::keep(0x1321d37usize, "49 8b 85 b8 03 00 00 49 2b 85 b0 03 00 00 48 c1 f8 04", "Building records"),
        Point::keep(0x1321d60usize, "49 8b 85 b0 03 00 00 48 8b 0c 06 48 89 4d a8 83 79 14 00 74 2b", "Installed building"),
        Point::keep(0x1321d75usize, "80 79 6b 00 74 0a 41 80 bd d8 2d 00 00 00 74 09 80 b9 78 07 00 00 00 74 12", "Fort, disabled fort and manufactory"),
        Point::keep(0x1321db5usize, "f3 0f 10 05 b7 cc 01 01", "City size factor").uses(&[CITY_SCALE]),
        Point::keep(0x132204eusize, "49 8b 8d 88 03 00 00 83 79 60 00", "Siege breach"),
        Point::keep(0x132207ausize, "49 63 8d 04 04 00 00", "Siege smoke amount"),
        Point::keep(0x132223fusize, "48 8b 81 78 9a 00 00 48 85 c0 74 05 39 70 18 74 1c 41 8b 85 2c 04 00 00", "Horde and devastation"),
        Point::keep(0x13223c3usize, "41 f6 85 58 09 00 00 40", "Port blockade"),
        Point::keep(0x132240cusize, "f3 41 0f 10 b4 24 04 06 00 00 49 8d 94 24 f0 03 00 00", "Port marker angle and position"),
        Point::keep(0x13224d8usize, "f2 41 0f 10 84 24 e8 02 00 00 f2 0f 11 45 c0 41 8b 84 24 f0 02 00 00", "Flag and capital position"),
        Point::keep(0x1322588usize, "f3 0f 58 35 c8 c4 01 01", "Capital height offset").uses(&[CAPITAL_OFFSET]),
        Point::keep(0x1323911usize, "48 8b 9e b8 00 00 00", "Trade post entity"),
        Point::keep(0x1323a8cusize, "f3 0f 10 b6 b0 05 00 00", "City orientation"),
        Point::keep(0x1323b9busize, "48 8d 96 f4 02 00 00", "City anchor"),
        Point::keep(0x1323be4usize, "83 b8 a0 01 00 00 00", "Port shape"),
        Point::keep(0x1323e67usize, "48 8b 81 c8 02 00 00", "Marker terrain"),
        Point::keep(0x1323e7cusize, "f6 80 28 02 00 00 04", "Floating text terrain gate"),
        Point::keep(0x1323e92usize, "83 b9 e0 02 00 00 00", "Queued text count"),
        Point::keep(0x1323ec8usize, "48 8b 81 d0 02 00 00", "First queued text"),
        Point::keep(0x1323ed2usize, "48 63 83 f8 00 00 00 48 83 c0 3e 48 8d 0c 40 f2 0f 10 04 8f", "Text position index"),
        Point::keep(0x1323efdusize, "66 0f 6e 83 d8 00 00 00", "Horizontal text displacement"),
        Point::keep(0x1323f1cusize, "66 0f 6e 83 dc 00 00 00", "Vertical text displacement"),
        Point::keep(0x1323f52usize, "80 bf e4 02 00 00 00 74 06 c6 41 18 01", "Defer text removal during list traversal"),
        Point::keep(0x1323fd7usize, "4d 8b 40 38", "Floating text shape key"),
        Point::keep(
            0x1324ccausize,
            "8b 85 84 00 00 00 83 c0 fc 8d 4b ff 44 8b d1 44 0f 49 d0 44 3b d2 7d 05 44 8b d2 eb 07 44 3b d1 44 0f 4f d1",
            "Select an outer city cell",
        ),
        Point::keep(0x1323f65usize, "48 8b 41 10 48 85 d2 74 04 48 89 42 10 48 85 c0 74 04 48 89 50 08", "Text queue links"),
        Point::keep(0x1323f84usize, "48 89 87 d0 02 00 00 48 3b 8f d8 02 00 00 75 07 48 89 97 d8 02 00 00", "Text queue ends"),
        Point::keep(0x15ab810usize, "48 8b 41 08 0f 57 c0 f3 0f 10 91 f4 00 00 00 f3 0f 59 48 40 f3 0f 58 89 f0 00 00 00", "Floating text rate and lifetime"),
        Point::keep(0x13248a6usize, "49 8b 44 24 28 83 b8 5c 01 00 00 00 0f 84 42 23 00 00 83 b8 60 01 00 00 00", "City shape dimensions"),
        Point::keep(0x1324943usize, "45 8b 64 24 20 44 89 65 70", "Province number and city seed"),
        Point::keep(0x1324950usize, "45 8b 7e 2c 41 ff cf 44 89 7d 68 41 8b 46 28 ff c8", "Province grid dimensions"),
        Point::keep(0x1324c18usize, "48 8b 80 60 09 00 00 48 89 85 f8 01 00 00 48 85 c0 74 0e 48 8b 40 08 83 78 10 00", "Inland trade center"),
        Point::keep(0x132530ausize, "8b 50 14", "Trade center level"),
        Point::keep(0x1324e8busize, "49 8b 96 f8 02 00 00", "City mask"),
        Point::keep(0x1324e9dusize, "0f af 4a 10 41 8b c0 0f af 42 1c 03 c8 48 63 c9 48 8b 42 28 80 3c 01 64", "Mask pixel and row strides and bytes"),
        Point::keep(0x1324eb7usize, "49 8b 86 00 03 00 00 44 0f af 40 1c 44 0f af 58 10 45 03 c3 49 63 c8 48 8b 40 28 80 3c 01 64", "Canal mask sampling"),
        Point::keep(0x1324eefusize, "49 8b 46 10 0f bf 14 48 eb 05", "Province pixel"),
        Point::keep(0x131e729usize, "48 81 c1 d8 01 00 00 f3 0f 10 0a e8 77 1e 57 ff", "Height sampling"),
        Point::keep(0x1325a99usize, "48 8b 90 48 04 00 00", "Province religion"),
        Point::keep(0x131f6a7usize, "48 8b 91 40 04 00 00", "Local culture"),
        Point::keep(0x131f6beusize, "48 8b 92 d0 03 00 00", "First house culture"),
        Point::keep(0x131f6e2usize, "48 8b 92 d8 03 00 00", "Second house culture"),
        Point::keep(0x131f752usize, "48 8b 91 28 12 00 00", "Primary culture"),
        Point::keep(0x131f7dausize, "48 8b 90 88 00 00 00 48 8b 52 28", "Culture group and first graphics"),
        Point::keep(0x131f823usize, "48 8b 52 30", "Second group graphics"),
        Point::keep(0x1327104usize, "4d 39 b9 c0 00 00 00", "Movement visibility"),
        Point::keep(0x132711busize, "48 03 87 a8 1c 00 00", "Province array"),
        Point::keep(0x1327337usize, "48 8b 8e a8 01 00 00", "Unit place"),
        Point::keep(0x13273bfusize, "ff 90 80 00 00 00", "Army classification"),
        Point::keep(0x13273e8usize, "83 be 28 01 00 00 00 7e 0d 83 be 10 01 00 00 00", "Unit movement eligibility"),
        Point::keep(0x1327414usize, "ff 50 68 48 83 b8 18 02 00 00 00", "Army and transport"),
        Point::keep(0x1327530usize, "48 8d 8a f8 14 00 00", "Country relations"),
        Point::keep(0x1327547usize, "8b 05 57 63 01 01", "First special allegiance").uses(&[0x233d8a4]),
        Point::keep(0x1327556usize, "8b 0d 7c 63 01 01", "Second special allegiance").uses(&[0x233d8d8]),
        Point::keep(0x1327565usize, "8b 15 71 63 01 01", "Third special allegiance").uses(&[0x233d8dc]),
        Point::keep(0x13275a9usize, "ff 90 90 00 00 00", "Special army ownership"),
        Point::keep(0x1327693usize, "f3 41 0f 10 42 30 0f 2f 40 30 77 30", "Place progress comparison"),
        Point::keep(0x13276eausize, "ff 90 88 00 00 00", "Fleet classification"),
        Point::keep(0x1327855usize, "48 8b 8e f8 01 00 00 48 85 c9 74 12 48 8b 01 ff 50 50", "Mission and type"),
        Point::keep(0x1327aa4usize, "44 38 68 74 74 29 0f 28 45 a0 eb 27", "Siege animation"),
        Point::keep(
            0x1327821usize,
            "48 8d 0d 20 f1 a4 00 48 89 4d 38 48 89 4d 40 4c 8d 05 8d f3 a4 00 4c 89 45 a0 48 89 45 a8 48 8d 15 12 23 a4 00 48 89 55 28 48 89 4d 30",
            "Unit animation pairs",
        ),
        Point::keep(0x1d76bc4usize, "61 74 74 61 63 6b 00", "Siege and combat animation name"),
        Point::keep(0x13278aausize, "f3 0f 10 3d ce 71 01 01", "Naval model scale").uses(&[NAVAL_SCALE]),
        Point::keep(0x1327ab8usize, "80 be 04 02 00 00 00", "Retreat animation"),
        Point::keep(0x1327af3usize, "49 8d 8c 24 28 0a 00 00", "Combat phase source"),
        Point::keep(0x132b6f2usize, "49 63 88 90 08 00 00 49 8b 80 e8 00 00 00 4c 63 80 e4 00 00 00", "Coin power"),
        Point::keep(0x132b827usize, "4c 8b 89 80 00 00 00", "Coin bounds method"),
        Point::keep(0x132b86eusize, "f2 0f 10 87 2c 04 00 00 f2 0f 11 44 24 58 8b 87 34 04 00 00", "Coin stack origin"),
        Point::keep(0x132b8afusize, "f3 0f 59 84 81 c8 6c d7 01", "Horizontal coin displacement"),
        Point::keep(0x132b8cbusize, "f3 0f 59 8c 81 a8 6c d7 01", "Vertical coin displacement"),
        Point::keep(COIN_X, "00 00 00 bf 00 00 00 3f 00 00 00 00 00 00 80 bf 00 00 80 3f 00 00 00 3f 00 00 00 bf", "Coin column layout"),
        Point::keep(COIN_Z, "00 00 80 3f 00 00 80 3f 00 00 00 00 00 00 00 00 00 00 00 00 00 00 80 bf 00 00 80 bf", "Coin row layout"),
        Point::keep(
            0x132bad3usize,
            "49 8b b5 e8 00 00 00 49 8b da 48 85 f6 74 14 48 8b 06 48 8b ce ff 50 40 84 c0 74 07 48 8b 9e a8 00 00 00",
            "Trade location and active node",
        ),
        Point::keep(0x132bb14usize, "83 3d ed 2c 01 01 00", "Trade node setting").uses(&[TRADE_NODES]),
        Point::keep(0x132bb2fusize, "ff 52 40 84 c0 74 11 41 8b 45 20 39 83 dc 00 00 00", "Active node and location"),
        Point::keep(0x132bca9usize, "48 8b 8f d0 00 00 00", "Trade node entity"),
        Point::keep(0x132be1ausize, "48 8d 97 14 04 00 00", "Trade node position"),
        Point::keep(0x132c423usize, "49 39 b0 b0 14 00 00", "Capital province"),
        Point::keep(0x132c495usize, "48 8b 80 80 14 00 00 48 8b 0c c8 48 89 8c 24 d8 00 00 00 48 8b 41 28 48 2b 41 20", "Envoy bucket and list"),
        Point::keep(0x132c4d8usize, "80 7d 40 00", "Envoy availability"),
        Point::keep(0x132c530usize, "48 8b 4d 10 48 85 c9 0f 84 71 02 00 00 48 8b 01 ff 90 c0 00 00 00", "Envoy assignment and travel"),
        Point::keep(0x132c555usize, "ff 50 70 3c 01 75 26 48 8b 45 10 48 83 b8 a0 00 00 00 00 74 18 48 8b 40 40", "Envoy type and viewer restriction"),
        Point::keep(0x132c5a6usize, "ff 90 b8 00 00 00", "Envoy progress"),
        Point::keep(0x132c722usize, "ff 90 b0 00 00 00 48 8b f8 48 8b 4d 10 48 8b 11 ff 92 a8 00 00 00", "Envoy endpoints"),
        Point::keep(0x1092691usize, "4c 8d 69 18 49 8b 45 00 49 89 45 08", "Path vector"),
        Point::keep(0x10926f4usize, "49 8b 4e 60 49 89 4e 68 8d 14 40 49 8b 46 70 48 2b c1 48 c1 f8 02 48 b9 ab aa aa aa aa aa aa aa", "Spline storage"),
        Point::keep(0x10927a4usize, "41 89 46 78 4d 8b 56 30", "First step points and map"),
        Point::keep(0x10a7059usize, "48 8b 88 60 22 00 00 83 b9 b0 00 00 00 00", "Trade state"),
        Point::keep(0x10a707ausize, "4d 8b 5e 78 4d 8b 53 68 4d 8b 43 70", "Route origin and province list"),
        Point::keep(0x10a70a8usize, "f6 81 28 02 00 00 08", "Land in trade area"),
        Point::keep(0x10a70bausize, "f6 81 29 02 00 00 20", "Restricted trade area"),
        Point::keep(0x10a70c7usize, "49 8b 86 80 00 00 00 33 d2 4c 8b 58 30", "Destination trade node"),
        Point::keep(0x13f7f99usize, "48 8b 81 a8 00 00 00 48 2b 81 a0 00 00 00", "Caravan vector"),
        Point::keep(
            0x13f805eusize,
            "41 80 be 88 00 00 00 00 0f 84 53 01 00 00 f3 0f 59 35 ac 69 f4 00 f3 41 0f 58 76 58 44 0f 2f c6",
            "Caravan turn and progress",
        )
        .uses(&[TURN_SPEED]),
        Point::keep(0x13f8096usize, "f3 41 0f 59 4e 4c 0f 28 c2 f3 41 0f 59 46 54 f3 0f 58 c8 f3 41 0f 11 4e 48", "Caravan turning angles"),
        Point::keep(0x13f81bfusize, "49 8d 76 14", "Caravan position"),
        Point::keep(0x13f81d7usize, "41 83 be 84 00 00 00 00", "Direction of travel"),
        Point::keep(0x13f81efusize, "f3 0f 59 05 25 68 f4 00", "Movement speed").uses(&[TRAVEL_SPEED]),
        Point::keep(0x13f8211usize, "45 8b 86 80 00 00 00", "Spline segment"),
        Point::keep(0x13f8618usize, "49 8b 87 90 00 00 00 49 2b 87 88 00 00 00", "Route control points"),
        Point::keep(0x13f87a0usize, "49 63 46 68", "Caravan origin"),
        Point::keep(0x13f798dusize, "48 8b 5f 6c", "Caravan flag"),
        Point::keep(0x13f87fbusize, "49 8b 4e 78", "Caravan model"),
        Point::keep(0x13f8959usize, "f3 41 0f 59 46 44", "Caravan dimension"),
        Point::keep(0x10a7bfausize, "41 f7 72 04 49 8b 42 08", "Religion buckets"),
        Point::keep(0x10a7c13usize, "48 8d 8e 90 00 00 00", "Religion name"),
        Point::keep(0x10a7c41usize, "48 8b 7f 08", "Next religion"),
        Point::keep(0x10a7c95usize, "4c 8b b6 78 05 00 00", "Papacy"),
        Point::keep(0x10a7ca1usize, "49 8b 7e 60 48 8b 07 48 8b cf ff 50 40 4c 8b 15 c3 81 29 01", "Papal holder and validity"),
        Point::keep(0x10a7cb9usize, "49 8b 8a a8 25 00 00 8b 47 70 ff c8", "Papal record collection and index"),
        Point::keep(0x10a7cc7usize, "48 8d 34 80 48 c1 e6 04 48 03 71 30", "Papal record stride and base"),
        Point::keep(0x10a7cd5usize, "48 8b 35 e4 10 3b 01 48 8b 76 40", "Default and current papal record").uses(&[EMPTY_RECORD]),
        Point::keep(0x10a7ce0usize, "49 8d 8a d0 1d 00 00 e8 84 80 02 ff", "Current date"),
        Point::keep(0x10a7d00usize, "48 8d 8e f0 00 00 00 e8 64 80 02 ff", "Papal date"),
        Point::keep(0x10a7d21usize, "2b e9 48 8b b4 24 50 01 00 00 83 fd 1e", "Papal smoke day limit"),
        Point::keep(0x10a7d34usize, "49 8b 46 58", "Papal controller"),
        Point::keep(0x10a7d52usize, "8b 81 b8 14 00 00", "Controller capital"),
        Point::method(TEXT_CLASS, 0, 0x15ab7a0, "Destroy floating text"),
        Point::method(TEXT_CLASS, 8, 0x15a1eb0, "Test floating text visibility"),
        Point::method(TEXT_CLASS, 0x78, 0x15abc40, "Submit floating text"),
        Point::keep(0x15abc40, "48 83 ec 28 48 8b 41 08 4c 8b d1 48 89 4c 24 30 48 8d 0d 09 c4 db 00", "Floating text view lists")
            .uses(&[FLOATING_TEXT_VIEW_LISTS]),
    ]);
    points
}
