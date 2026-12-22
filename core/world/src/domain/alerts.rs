//! Run the game's condition switch with private, short-lived native storage.
//! Its constructor supplies the game's own slot keys and default texts. No
//! window, offer, settings vector or world pointer belongs to a publication.
use super::{GameText, MapUnitId, ProvinceId, Tag};
use crate::{commands::movement, GResult};
use eu4_harmony_core_native::{
    containers, game_string, hooked_memory,
    memory::Memory,
    mid_hook,
    objects::{
        application::globals::SETTINGS,
        world::trade_nodes::{NODES, NODE_COUNT, NODE_SIZE},
        InGameIdler, Province, Unit, World,
    },
    points::{GameFunction, Point},
    replace_hook,
};
use std::cell::{Cell, RefCell};

pub const COUNT: usize = 0x72;
pub const STRIDE: usize = 0xa8;
pub const PRIORITY: usize = 0xc8;
pub const TEXT: usize = 0x58;
const SIZE: usize = InGameIdler::MESSAGE_ICON_HOLDER_SIZE;
const NEW: GameFunction<3> = GameFunction::at(0xdf20f0);
static DROP: super::CheckedCall<1> = super::CheckedCall::direct(0x81ec4d, "e8 2e 65 5d 00", "Destroy the alert manager");
pub const SHOW_WINDOW: GameFunction<2> = GameFunction::at(0xe0cf40);
pub const HIDE_WINDOW: GameFunction<2> = GameFunction::at(0xe0cf80);
pub const SET_ICON: GameFunction<6> = GameFunction::at(0xe0cfb0);
pub const SET_BANNER: GameFunction<4> = GameFunction::at(0xe0d180);
pub const REBUILD_TOOLTIP: GameFunction<2> = GameFunction::at(0xe02260);
const UPDATE: GameFunction<1> = GameFunction::at(0xdf5860);
const MAX_TARGETS: usize = 16384;
const MAX_BYTES: usize = 1 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Ord, PartialOrd, Hash)]
pub struct AlertSlotId(u8);
impl AlertSlotId {
    pub fn new(index: usize) -> Option<Self> {
        (index < COUNT).then_some(Self(index as u8))
    }
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Index in the current world's inline trade node array. No native address
/// survives publication or a change of world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TradeNodeId(usize);

impl TradeNodeId {
    pub const fn slot_index(self) -> usize {
        self.0
    }

    pub(super) fn identify(m: &Memory, world: World, node: usize) -> GResult<Option<Self>> {
        let nodes = m.ptr(world.addr() + NODES)?;
        let count = containers::bounded(m.i32(world.addr() + NODE_COUNT)?, MAX_TARGETS)?;
        Ok(Self::index(nodes, count, node))
    }

    fn index(nodes: usize, count: usize, node: usize) -> Option<Self> {
        let offset = node.checked_sub(nodes)?;
        let index = offset / NODE_SIZE;
        (nodes != 0 && offset.is_multiple_of(NODE_SIZE) && (1..count).contains(&index)).then_some(Self(index))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AlertAction {
    CountryPage(u8),
    Diplomacy(Tag),
    MacrobuilderTab(u8),
    CycleCountries(Box<[Tag]>),
    CycleProvinces(Box<[ProvinceId]>),
    CenterProvinces(Box<[ProvinceId]>),
    CenterProvince(ProvinceId),
    CycleUnits(Box<[MapUnitId]>),
    CycleTradeNodes(Box<[TradeNodeId]>),
    OpenTradeNode(TradeNodeId),
    SelectProvince(ProvinceId),
    Window(AlertSlotId),
    None,
}
impl AlertAction {
    fn bytes(&self) -> usize {
        match self {
            Self::CycleCountries(ids) => size_of_val(&**ids),
            Self::CycleTradeNodes(ids) => size_of_val(&**ids),
            Self::CycleUnits(ids) => size_of_val(&**ids),
            Self::CycleProvinces(ids) | Self::CenterProvinces(ids) => size_of_val(&**ids),
            _ => 0,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TargetCounts {
    pub countries: u32,
    pub provinces: u32,
    pub groups: u32,
}
impl TargetCounts {
    fn label(self) -> GResult<GameText> {
        let n = self.countries.max(self.groups).max(self.provinces);
        if n == 0 {
            return Ok(GameText::empty());
        }
        super::bar::text(n.to_string().into_bytes())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overlay {
    pub sprite: GameText,
    pub hidden: bool,
    pub frame: u32,
    pub scale_bits: u32,
}
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Decoration {
    pub overlay: Option<Overlay>,
    pub alternate_banner: Option<bool>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub slot: AlertSlotId,
    pub priority: u8,
    pub frame: u8,
    pub decoration: Decoration,
    pub instant: GameText,
    pub delayed: GameText,
    pub flags: [u8; 4],
    pub counts: TargetCounts,
    pub count_text: GameText,
    pub action: AlertAction,
}
impl Alert {
    fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.count_text.byte_len()
            + self.instant.byte_len()
            + self.delayed.byte_len()
            + self.action.bytes()
            + self.decoration.overlay.as_ref().map_or(0, |o| o.sprite.byte_len())
    }
}
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PublishedAlerts {
    active: Box<[Alert]>,
    pub tutorial: bool,
}
impl PublishedAlerts {
    #[cfg(feature = "testing")]
    pub fn for_test(row: Alert) -> Self {
        Self { active: Box::new([row]), tutorial: false }
    }

    pub fn active(&self) -> &[Alert] {
        &self.active
    }
    pub fn get(&self, slot: AlertSlotId) -> Option<&Alert> {
        self.active.binary_search_by_key(&slot, |a| a.slot).ok().map(|i| &self.active[i])
    }
    pub fn variable_bytes(&self) -> usize {
        self.active.iter().map(Alert::bytes).sum()
    }
}

// Hooks are scoped by both thread and exact receiver. Even a nested call
// for a different manager must retain the original behavior.
thread_local! {
    static PRIVATE: Cell<usize> = const { Cell::new(0) };
    static SHOWN: Cell<u128> = const { Cell::new(0) };
    static DECORATIONS: RefCell<Vec<Decoration>> = const { RefCell::new(Vec::new()) };
}
/// A publication built on a thread that can also run GUI passes must not
/// route its private condition sweep back into the projection hook.
pub fn private(manager: usize) -> bool {
    manager != 0 && PRIVATE.get() == manager
}

mid_hook! {
    // The constructor allocates a temporary peace offer separately. Its
    // destructor does not free that allocation. Keep it in our own tail.
    OFFER(ctx) -> Allocate = 0xdf26a0, Initialize = 0xdf26a8 => {
        unsafe {
            *((ctx.rsi + 0x6f62) as *mut u8) = 1;
        }
        if private(ctx.rsi) {
            ctx.rax = ctx.rsi + SIZE;
            Exit::Initialize
        } else {
            Exit::Allocate
        }
    }
}
mid_hook! {
    LAYOUT(ctx) -> Native = 0xdf279e, Keys = 0xdf293c => {
        if private(ctx.rsi) {
            return Exit::Keys;
        }
        unsafe {
            ctx.rbx = *((ctx.rsi + 0x18) as *const usize);
            *(ctx.stack_addr(0x70) as *mut usize) = ctx.r12;
        }
        Exit::Native
    }
}
mid_hook! {
    SETTINGS_READ(ctx) -> Native = 0xdf4497, Ready = 0xdf4f44 => {
        if private(ctx.rsi) {
            return Exit::Ready;
        }
        let m = hooked_memory();
        ctx.rax = unsafe { *((m.base + SETTINGS) as *const usize) };
        Exit::Native
    }
}
mid_hook! {
    // The part before this point has resolved the actor. Supply exactly
    // the locals initialized by animation and the round-robin prologue.
    ANIMATION(ctx) -> Native = 0xdf596d, Conditions = 0xdf5e7a => {
        if !private(ctx.r12) {
            ctx.rax = unsafe { *((ctx.r9 + World::MAP_MANAGER) as *const usize) };
            return Exit::Native;
        }
        ctx.rbx = 0;
        ctx.r15 = 0;
        unsafe {
            *(ctx.frame_addr(0x290) as *mut usize) = ctx.r12 + 0x28;
            *(ctx.frame_addr(0) as *mut u32) = 0;
            *(ctx.frame_addr(0x1a8) as *mut usize) = 0;
        }
        Exit::Conditions
    }
}
mid_hook! {
    FILTER(ctx) -> Native = 0xdf5ec8, All = 0xdf5ef2 => {
        ctx.rdi = ctx.r12 + 0x28;
        if private(ctx.r12) {
            Exit::All
        } else {
            Exit::Native
        }
    }
}
mid_hook! {
    FINISH(ctx) -> Native = 0xdf6e77, Done = 0xdf6e9b => {
        ctx.set_r14d(unsafe { *(ctx.stack_addr(0x60) as *const u32) });
        if private(ctx.r12) && ctx.ebx() as usize == COUNT {
            Exit::Done
        } else {
            Exit::Native
        }
    }
}
replace_hook! {
    SHOW(ctx) => {
        if !private(ctx.rcx) {
            return Replace::Original;
        }
        SHOWN.set(SHOWN.get() | 1u128 << ctx.edx());
        // False means already visible. The caller builds the tooltip itself.
        ctx.rax = 0;
        Replace::Return
    }
}
replace_hook! {
    CREATE(ctx) => {
        if !private(ctx.rcx) {
            return Replace::Original;
        }
        let slot = ctx.edx();
        if (slot as usize) < COUNT {
            SHOWN.set(SHOWN.get() | 1u128 << slot);
            let _ = REBUILD_TOOLTIP.call(&hooked_memory(), [ctx.rcx, slot as usize]);
        }
        Replace::Return
    }
}
replace_hook! {
    HIDE(ctx) => {
        if !private(ctx.rcx) {
            return Replace::Original;
        }
        SHOWN.set(SHOWN.get() & !(1u128 << ctx.edx()));
        Replace::Return
    }
}
replace_hook! {
    ICON(ctx) => {
        if !private(ctx.rcx) {
            return Replace::Original;
        }
        let m = hooked_memory();
        if let Ok(sprite) = read_text(&m, ctx.r8) {
            let frame = unsafe { *(ctx.stack_addr(0x28) as *const u32) };
            let scale_bits = unsafe { *(ctx.stack_addr(0x30) as *const u32) };
            DECORATIONS
                .with_borrow_mut(|d| d[ctx.edx() as usize].overlay = Some(Overlay { sprite, hidden: ctx.r9 as u8 != 0, frame, scale_bits }));
        }
        Replace::Return
    }
}
replace_hook! {
    BANNER(ctx) => {
        if !private(ctx.rcx) {
            return Replace::Original;
        }
        DECORATIONS.with_borrow_mut(|d| d[ctx.edx() as usize].alternate_banner = Some(ctx.r9 as u8 != 0));
        Replace::Return
    }
}
mid_hook! {
    // Slot 0x23 inlines the icon setter. EDI already holds the frame.
    INLINE_ICON(ctx) -> Continue = 0xe024d6 => {
        if private(ctx.r14) {
            let m = hooked_memory();
            if let Ok(sprite) = read_text(&m, m.base + 0x2462fe8) {
                DECORATIONS.with_borrow_mut(|d| {
                    d[0x23].overlay = Some(Overlay { sprite, hidden: false, frame: ctx.edi(), scale_bits: 0.5f32.to_bits() })
                });
            }
            ctx.rcx = 0;
        } else {
            ctx.rcx = unsafe { *((ctx.r14 + 0x1740) as *const usize) };
        }
        Exit::Continue
    }
}

fn read_text(m: &Memory, at: usize) -> GResult<GameText> {
    let mut bytes = game_string::read(m, at)?;
    if let Some(end) = bytes.iter().position(|&v| v == 0) {
        bytes.truncate(end);
    }
    super::bar::text(bytes)
}

const COUNTRY_LIST: usize = 0x4c90;
const PROVINCE_LIST: usize = 0x5740;
const TARGET_STRIDE: usize = 0x18;
const ARMY_TARGETS: usize = 0x6dd0;
const FLEET_TARGETS: usize = 0x6db8;
const GUARD: GameFunction<3> = GameFunction::at(0xdf57a0);

const EXPLORERS: usize = 0x6da0;
const EXPLORER_FLEET: GameFunction<2> = GameFunction::at(0x9dd840);
const POLICY_NODES: usize = 0x6d78;
const MERCHANT_NODES: usize = 0x6d90;

fn trade_targets(m: &Memory, world: World, array: usize) -> GResult<AlertAction> {
    let nodes = m.ptr(world.addr() + NODES)?;
    let count = containers::bounded(m.i32(world.addr() + NODE_COUNT)?, MAX_TARGETS)?;
    let mut ids = Vec::new();
    for node in containers::array(m, array - containers::ARRAY_DATA, MAX_TARGETS)? {
        if let Some(id) = TradeNodeId::index(nodes, count, node) {
            ids.push(id);
        }
    }
    Ok(AlertAction::CycleTradeNodes(ids.into_boxed_slice()))
}

const THRESHOLD: usize = 0x233ef7c;

fn unit_targets(m: &Memory, country: usize) -> GResult<AlertAction> {
    use eu4_harmony_core_native::objects::army_rva::FIND_ID;
    let first = m.ptr(country + 0x23f0)?;
    let count = containers::bounded(m.i32(country + 0x23fc)?, MAX_TARGETS)?;
    let limit = m.i32(m.at(THRESHOLD))?;
    let mut units = Vec::new();
    for i in 0..count {
        let entry = m.ptr(first + i * 8)?;
        if entry == 0 || m.i32(entry + 0x54)? >= m.i32(entry + 0x50)? {
            continue;
        }
        let denominator = m.i32(entry + 0x5c)?;
        let ratio = if denominator == 0 { -1 } else { (i64::from(m.i32(entry + 0x58)?) * 1000 / i64::from(denominator)) as i32 };
        if ratio > limit {
            continue;
        }
        // Only resolve the reference. The native click also caches it in the entry.
        let object = FIND_ID.call(m, [entry + 0x40])?;
        if let Some(unit) = object.checked_sub(0x10).and_then(Unit::from_addr) {
            if let Some(id) = movement::identity(m, unit)? {
                units.push(id);
            }
        }
    }
    Ok(AlertAction::CycleUnits(units.into_boxed_slice()))
}

fn action(m: &Memory, world: World, base: usize, slot: AlertSlotId) -> GResult<AlertAction> {
    use AlertAction::*;
    let index = slot.index();
    let list = base + index * TARGET_STRIDE;
    Ok(match index {
        0 | 1 | 5 | 0x18 | 0x1b | 0x40 | 0x41 => CountryPage(0),
        3 | 0x1a => CountryPage(9),
        4 | 0x2c | 0x2e | 0x5e => CountryPage(2),
        0xa => MacrobuilderTab(2),
        0x14 | 0x57 => {
            let ctx = crate::world_context_any(m)?;
            let Some(actor) = ctx.player.acting() else { return Ok(None) };
            let country = crate::country(m, &ctx, actor)?.addr();
            if index == 0x14 {
                let map = crate::province_array(m, world)?;
                let mut ids = Vec::new();
                for node in containers::nodes(m, country + 0x1348, MAX_TARGETS)? {
                    let Some(id) = ProvinceId::new(node.item as u32) else { continue };
                    let Some(p) = map.get(id.get() as usize) else { continue };
                    if m.u8(p.addr() + 0x958)? & 0x40 != 0 {
                        ids.push(id);
                    }
                }
                if ids.is_empty() {
                    None
                } else {
                    CenterProvinces(ids.into_boxed_slice())
                }
            } else {
                unit_targets(m, country)?
            }
        }
        0x37 => {
            // The native receiver cycles explorer names, then asks each
            // candidate province for the fleet sailing under that explorer.
            let provinces = containers::items(m, list + PROVINCE_LIST, MAX_TARGETS)?;
            let mut units = Vec::new();
            for name in containers::chain(m, m.ptr(base + EXPLORERS)?, 0x28, MAX_TARGETS)? {
                for &province in &provinces {
                    let Some(fleet) = Unit::from_addr(EXPLORER_FLEET.call(m, [province, name])?) else { continue };
                    if let Some(id) = movement::identity(m, fleet)? {
                        units.push(id);
                        break;
                    }
                }
            }
            CycleUnits(units.into_boxed_slice())
        }
        0x4f => trade_targets(m, world, base + POLICY_NODES)?,
        0x5d => trade_targets(m, world, base + MERCHANT_NODES)?,
        0xb | 0x4b => {
            let mut units = Vec::new();
            for ptr in containers::pointers(m, base + if index == 0xb { ARMY_TARGETS } else { FLEET_TARGETS }, MAX_TARGETS)? {
                if let Some(unit) = Unit::from_addr(ptr) {
                    if let Some(id) = movement::identity(m, unit)? {
                        units.push(id);
                    }
                }
            }
            CycleUnits(units.into_boxed_slice())
        }
        0xc | 0xe | 0x13 | 0x1c | 0x1f | 0x2f | 0x3a => CountryPage(10),
        0xd | 0x55 => CountryPage(8),
        0x10 | 0x23 | 0x2b | 0x2d | 0x36 | 0x49 | 0x50 | 0x58 | 0x69 | 0x70 => CountryPage(6),
        0x11 | 0x17 => CountryPage(1),
        0x12 | 0x20 | 0x6a => CountryPage(11),
        0x16 => CountryPage(7),
        0x24 => CountryPage(4),
        0x29 => CountryPage(12),
        0x33 | 0x68 => CountryPage(3),
        0x3b | 0x3f | 0x5a | 0x6c..=0x6f => CountryPage(13),
        0x45 | 0x71 => {
            let mut ids = Vec::new();
            for group in containers::entries(m, list + 0x61f0, 0x18, MAX_TARGETS)? {
                if let Some(p) = Province::from_addr(m.ptr(group + 8)?) {
                    if let Some(id) = ProvinceId::new(p.id(m)? as u32) {
                        ids.push(id);
                    }
                }
            }
            CycleProvinces(ids.into_boxed_slice())
        }
        8 | 0x21 | 0x3d | 0x3e => {
            let ctx = crate::world_context_any(m)?;
            let mut ids = Vec::new();
            for value in containers::items(m, list + COUNTRY_LIST, MAX_TARGETS)? {
                let tag = Tag(value as u64);
                if !tag.normal() {
                    continue;
                }
                if let Some(p) = crate::country(m, &ctx, tag)?.capital(m)? {
                    if let Some(id) = ProvinceId::new(p.id(m)? as u32) {
                        ids.push(id);
                    }
                }
            }
            CycleProvinces(ids.into_boxed_slice())
        }
        0x1d | 0x26 | 0x35 | 0x5f..=0x61 | 0x64..=0x66 | 0x6b => {
            let mut provinces = Vec::new();
            for ptr in containers::items(m, list + PROVINCE_LIST, MAX_TARGETS)? {
                if let Some(p) = Province::from_addr(ptr) {
                    if let Some(id) = ProvinceId::new(p.id(m)? as u32) {
                        provinces.push(id);
                    }
                }
            }
            if let [one] = provinces.as_slice() {
                SelectProvince(*one)
            } else {
                CycleProvinces(provinces.into_boxed_slice())
            }
        }
        2 | 0xf | 0x25 | 0x30 | 0x39 | 0x42..=0x44 | 0x47 | 0x67 => {
            let tags: Vec<_> = containers::items(m, list + COUNTRY_LIST, MAX_TARGETS)?.into_iter().map(|v| Tag(v as u64)).filter(|tag| tag.normal()).collect();
            match tags.as_slice() {
                [] => None,
                [tag] => Diplomacy(*tag),
                _ => CycleCountries(tags.into_boxed_slice()),
            }
        }
        7 | 9 | 0x15 | 0x19 | 0x27 | 0x28 | 0x53 => None,
        _ => Window(slot),
    })
}

fn collect(m: &Memory, world: World, base: usize, tutorial: bool) -> GResult<PublishedAlerts> {
    let mut active = Vec::new();
    let mut remaining = MAX_BYTES;
    let mut decorations = DECORATIONS.take();
    for (index, decoration) in decorations.iter_mut().enumerate() {
        if SHOWN.get() & (1u128 << index) == 0 {
            continue;
        }
        let at = base + STRIDE * index;
        let slot = AlertSlotId(index as u8);
        // Use the game's own count guard, including its vector-of-groups stride.
        let mut guard = [0u64; 3];
        GUARD.call(m, [guard.as_mut_ptr() as usize, base, index])?;
        let counts = TargetCounts { countries: (guard[1] >> 32) as u32, provinces: guard[2] as u32, groups: (guard[2] >> 32) as u32 };
        let row = Alert {
            slot,
            priority: m.u8(at + PRIORITY)?,
            frame: index as u8 + 1,
            decoration: std::mem::take(decoration),
            instant: read_text(m, at + TEXT)?,
            delayed: read_text(m, at + TEXT + game_string::OBJECT)?,
            flags: m.u32(at + TEXT + 0x40)?.to_le_bytes(),
            count_text: counts.label()?,
            counts,
            action: action(m, world, base, slot)?,
        };
        if row.bytes() > remaining {
            return Err("alert publication exceeds its byte limit".to_string().into());
        }
        remaining -= row.bytes();
        active.push(row);
    }
    Ok(PublishedAlerts { active: active.into_boxed_slice(), tutorial })
}

struct Evaluation;
impl Drop for Evaluation {
    fn drop(&mut self) {
        PRIVATE.set(0);
        SHOWN.set(0);
        DECORATIONS.take();
    }
}

/// Only called under simulation ownership. The input is the GUI's copy of
/// the mod's priority settings. The live manager is never passed here.
pub fn evaluate(m: &Memory, world: World, priorities: &[u8; COUNT]) -> GResult<PublishedAlerts> {
    if PRIVATE.get() != 0 || SHOW.original_addr() == 0 {
        return Err("alert evaluator unavailable".to_string().into());
    }
    let mut storage = vec![0u64; (SIZE + 0x70) / 8];
    let base = storage.as_mut_ptr() as usize;
    PRIVATE.set(base);
    let _scope = Evaluation;
    DECORATIONS.set(vec![Decoration::default(); COUNT]);
    NEW.call(m, [base, 0, 0])?;
    let result = (|| {
        for (i, &priority) in priorities.iter().enumerate() {
            m.write(base + i * STRIDE + PRIORITY, &u32::from(priority).to_le_bytes())?;
        }
        UPDATE.call(m, [base])?;
        collect(m, world, base, m.u8(world.addr() + 0x7483)? != 0)
    })();
    DROP.target().call(m, [base])?;
    result
}

pub(super) fn points() -> Vec<Point> {
    vec![
        DROP.point(),
        Point::keep(0xe00495,"48 8b 9b 48 13 00 00","Alert controlled provinces").uses(&[0x1348]),
        Point::keep(0xe004b3,"48 8b 5b 10","Next controlled province").uses(&[0x10]),
        Point::keep(0xe004c7,"f6 80 58 09 00 00 40","Province alert flag").uses(&[0x958]),
        Point::keep(0xe00998,"4c 8b b2 f0 23 00 00 48 63 82 fc 23 00 00","Unit alert entries").uses(&[0x23f0,0x23fc]),
        Point::keep(0xe009c3,"8b 46 54 39 46 50 0f 8e f6 00 00 00 4c 63 4e 5c","Unit alert progress and denominator").uses(&[0x54,0x50,0x5c]),
        Point::keep(0xe009dd,"48 63 4e 58","Unit alert numerator").uses(&[0x58]),
        Point::keep(0xe00a06,"3b 05 70 e5 53 01","Unit alert threshold").uses(&[THRESHOLD]),
        Point::keep(0xe00b0d,"48 8d 4f 40 e8 1a ec 6c 00","Resolve the alert unit").uses(&[0x40,0x14cf730]),
        Point::keep(0xe00b1b,"4c 8d 70 f0","Unit from its registered object").uses(&[(-0x10isize) as usize]),
        Point::keep(0x81ec52, "ba 00 70 00 00", "Size of the alert manager").uses(&[SIZE]),
        Point::keep(0xe006ae, "4d 8b 8a f8 61 00 00 4d 2b 8a f0 61 00 00", "Grouped province targets").uses(&[0x61f0, 0x61f8]),
        Point::keep(0xe00703, "48 8b 74 c8 08", "Province in an alert group").uses(&[8]),
        Point::keep(0xdf20f0, "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56", "Initialize private alert storage"),
        Point::mid_hook(0xdf2699, "c6 86 62 6f 00 00 01", "Keep the private peace offer with its owner", &OFFER).uses(&[0x6f62]),
        Point::keep(0xdf26a0, "8d 48 70 e8 2c 0c c4 00", "Allocate the live peace offer").uses(&[0x70]),
        Point::keep(0xdf26a8, "48 8b d0 48 89 85 c8 1d 00 00", "Initialize the peace offer"),
        Point::mid_hook(0xdf2795, "48 8b 5e 18 4c 89 64 24 70", "Omit GUI coordinates in private alert storage", &LAYOUT).uses(&[0x18, 0x70]),
        Point::keep(0xdf279e, "4c 89 65 80", "Continue alert layout"),
        Point::keep(0xdf293c, "4c 89 64 24 50 4c 89 64 24 60", "Initialize alert localisation keys"),
        Point::mid_hook_after_call(0xdf4490, "48 8b 05 51 79 63 01", "Omit settings I/O during alert evaluation", &SETTINGS_READ).uses(&[SETTINGS]),
        Point::keep(0xdf4497, "48 8b 98 20 02 00 00", "Load disabled alert names"),
        Point::keep(0xdf4f44, "48 8b c6 48 81 c4 78 1e 00 00", "Alert manager constructor return"),
        Point::keep(0xdf4bdf, "49 69 cf a8 00 00 00 42 89 84 31 a0 00 00 00", "Configured alert priority").uses(&[STRIDE, PRIORITY - 0x28]),
        Point::keep(0xdf5860, "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56", "Evaluate all standard alerts"),
        Point::mid_hook(0xdf5966, "49 8b 81 00 1e 00 00 f3 0f 10 b0 10 03 00 00", "Skip animation and offers during simulation", &ANIMATION).uses(&[World::MAP_MANAGER]),
        Point::keep(0xdf596d, "f3 0f 10 b0 10 03 00 00", "Read animation time"),
        Point::keep(0xdf5975, "4d 8d 54 24 28 4c 89 95 90 02 00 00", "Slot array saved for condition evaluation").uses(&[0x28, 0x290]),
        Point::mid_hook(0xdf5ec3, "49 8d 7c 24 28", "Evaluate every private alert", &FILTER).uses(&[0x28]),
        Point::keep(0xdf5f0a, "83 fb 71 0f 87 32 0f 00 00 48 63 c3 48 8d 15 e3 a0 20 ff 8b 8c 82 b4 f7 df 00 48 03 ca ff e1", "Alert switch"),
        Point::keep(0xdf6e60, "ff c3 89 5d 00 49 ff c7 4c 89 bd a8 01 00 00 83 fb 72", "End of the alert slot array").uses(&[COUNT]),
        Point::mid_hook(0xdf6e72, "44 8b 74 24 60", "Keep private sweeps out of the live alert cache", &FINISH).uses(&[0x60]),
        Point::keep(0xdf6e77, "0f 8c 33 f0 ff ff", "Next alert"),
        Point::replace_hook(0xe0cf40, "48 83 ec 28 48 63 c2 4c 69 c0 a8 00 00 00", "Collect visible alert IDs", &SHOW),
        Point::replace_hook(0xe06fb0, "48 89 5c 24 18 89 54 24 10 55 56 57 41 54 41", "Collect inlined alert window creations", &CREATE),
        Point::replace_hook(0xe0cf80, "40 53 48 83 ec 20 48 63 c2 48 69 d8 a8 00 00 00", "Remove inactive alert IDs", &HIDE),
        Point::replace_hook(0xe0cfb0, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "Capture the alert icon", &ICON),
        Point::replace_hook(0xe0d180, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "Capture the alert banner", &BANNER),
        Point::keep(0xe024c2, "49 8b 87 30 0f 00 00 8b b8 70 05 00 00", "Inline alert icon frame"),
        Point::mid_hook(0xe024cf, "49 8b 8e 40 17 00 00", "Capture the inline alert icon", &INLINE_ICON).uses(&[0x1740]),
        Point::keep(0xe024d6, "48 85 c9 0f 84 d4 47 00 00", "Skip missing alert icons"),
        Point::keep(0xe0255e, "48 8d 15 83 0a 66 01", "Inline alert icon sprite").uses(&[0x2462fe8]),
        Point::keep(0xdf57a0, "33 c0 44 89 41 08 48 89 41 0c 89 41 14 48 89 11 49 63 c0 4c 8d 04 40 42 8b 84 c2 a0 4c 00 00 89 41 0c 42 8b 84 c2 50 57 00 00 89 41 10 4a 8b 84 c2 f8 61 00 00 4a 2b 84 c2 f0 61 00 00 48", "Capture alert target counts"),
        Point::keep(0xdf5800, "4c 63 41 08 4c 8b 09 4b 8d 04 40 49 8d 14 c1 8b 41 0c 39 82 a0 4c 00 00 75 30 8b 41 10 39 82 50 57 00 00 75 25 48 8b 82 f8 61 00 00 48 2b 82 f0 61 00 00 48 ba ab aa aa aa aa aa aa aa 48 c1 f8 03 48 0f af c2 3b 41 14 74 0d 49 69 c0 a8 00 00 00 42 c6 44 08 40 00 c3", "Reset temporary dismissals on target count changes"),
        Point::keep(EXPLORER_FLEET, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20", "Find an explorer fleet by name in a province"),
        Point::keep(0xe01888, "41 8b 8f 78 5c 00 00 85 c9 0f 84 fb 00 00 00 45 8b 87 b0 6d 00 00 45 85 c0 0f 84 eb 00 00 00 41 8b 87 68 24 00 00 ff c0 99 41 f7 f8 41 89 97 68 24 00 00 4d 8b af a0 6d 00 00 85 d2 74 10 83 ea 01 4d 8b 6d 28 75 f7", "Explorer names in cycle order").uses(&[EXPLORERS, 0x28]),
        Point::keep(0xe018e4, "49 8b 87 68 5c 00 00 45 85 f6 74 09 83 e9 01 48 8b 40 10 75 f7 48 8b 18 49 8b d5 48 8b cb e8 39 bf bd ff", "Search explorer provinces").uses(&[PROVINCE_LIST + 0x37 * TARGET_STRIDE, 0x10]),
        Point::keep(0xe01aae, "41 8b 8f 84 6d 00 00 85 c9 0f 84 d5 fe ff ff 41 8b 87 28 34 00 00 ff c0 99 f7 f9 41 89 97 28 34 00 00 48 63 c2 49 8b 97 78 6d 00 00 48 8b 14 c2 49 8b 4f 20 e8 a9 fc a2 ff", "Trade policy node cycle").uses(&[POLICY_NODES, POLICY_NODES + 12]),
        Point::keep(0xe01e18, "41 8b 8f 9c 6d 00 00 85 c9 0f 84 6b fb ff ff 41 8b 87 58 3d 00 00 ff c0 99 f7 f9 41 89 97 58 3d 00 00 48 63 c2 49 8b 97 90 6d 00 00 48 8b 14 c2 49 8b 4f 20 e8 3f f9 a2 ff", "Idle merchant node cycle").uses(&[MERCHANT_NODES, MERCHANT_NODES + 12]),
        Point::keep(0xe005ff, "49 8b 82 40 57 00 00", "Province cycle list").uses(&[PROVINCE_LIST]),
        Point::keep(0xe007fd, "48 8b 9b 90 4c 00 00", "Diplomacy cycle list").uses(&[COUNTRY_LIST]),
        Point::keep(0xe01312, "49 8b 87 d0 6d 00 00 4d 8b 8f d8 6d 00 00", "Army cycle targets").uses(&[ARMY_TARGETS]),
        Point::keep(0xe016ac, "49 8b 87 b8 6d 00 00 4d 8b 8f c0 6d 00 00", "Fleet cycle targets").uses(&[FLEET_TARGETS]),

]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_alert_filters_progress_and_uses_a_wide_ratio_before_resolving_units() {
        use eu4_harmony_core_native::{
            objects::{army_rva::FIND_ID, campaign::classes},
            test_image::{Image, Object},
        };
        extern "C" fn find(reference: usize) -> usize {
            unsafe { *(reference as *const usize) }
        }
        let image = Image::new();
        let m = image.memory();
        image.i32(THRESHOLD, 500).function(FIND_ID.rva(), find as *const ());
        let first = Object::new(0x50).u64(0, m.at(classes::ARMY) as u64).u64(Unit::ID, 41);
        let second = Object::new(0x50).u64(0, m.at(classes::ARMY) as u64).u64(Unit::ID, 42);
        let entry =
            |unit: &Object, progress, n, d| Object::new(0x60).u64(0x40, (unit.at() + 0x10) as u64).i32(0x50, 1).i32(0x54, progress).i32(0x58, n).i32(0x5c, d);
        let entries = Object::new(32)
            .points_to(0, entry(&first, 0, 100, 0))
            .points_to(8, entry(&first, 1, 0, 1))
            .points_to(16, entry(&second, 0, 501, 1000))
            .points_to(24, entry(&second, 0, 5000000, 10000000));
        let country = Object::new(0x2400).points_to(0x23f0, entries).i32(0x23fc, 4);
        let AlertAction::CycleUnits(ids) = unit_targets(m, country.at()).unwrap() else { panic!() };
        assert_eq!(ids.iter().map(|unit| unit.id).collect::<Vec<_>>(), [41, 42]);
    }

    #[test]
    fn explorer_names_resolve_to_fleet_identities_in_display_order() {
        use eu4_harmony_core_native::{
            objects::campaign::classes,
            test_image::{Image, Object},
        };
        extern "C" fn find(province: usize, name: usize) -> usize {
            unsafe { *((province + *(name as *const u8) as usize) as *const usize) }
        }
        let image = Image::new();
        let m = image.memory();
        image.function(EXPLORER_FLEET.rva(), find as *const ());
        let fleet = |id| Object::new(0x50).u64(0, m.at(classes::FLEET) as u64).u64(Unit::ID, id);
        let province = Object::new(16).points_to(0, fleet(41)).points_to(8, fleet(42));
        let names = Object::new(0x30).u8(0, 8).points_to(0x28, Object::new(0x30));
        let base = Object::new(SIZE).points_to(EXPLORERS, names).list(PROVINCE_LIST + 0x37 * TARGET_STRIDE, vec![(province, false)]);
        let world = World::from_addr(base.at()).unwrap();
        let AlertAction::CycleUnits(ids) = action(m, world, base.at(), AlertSlotId(0x37)).unwrap() else { panic!() };
        assert_eq!(ids.iter().map(|unit| unit.id).collect::<Vec<_>>(), [42, 41]);
    }

    #[test]
    fn dynamic_trade_alerts_publish_only_in_range_node_indices() {
        use eu4_harmony_core_native::test_image::Object;
        let m = &Memory { base: 0 };
        let nodes = Object::new(3 * NODE_SIZE);
        let data = Object::new(NODE_COUNT + 4).u64(NODES, nodes.at() as u64).i32(NODE_COUNT, 3);
        let world = World::from_addr(data.at()).unwrap();
        let array = Object::new(24).u64(0, (nodes.at() + 2 * NODE_SIZE) as u64).u64(8, nodes.at() as u64).u64(16, (nodes.at() + NODE_SIZE) as u64);
        for (index, at) in [(0x4f, POLICY_NODES), (0x5d, MERCHANT_NODES)] {
            let base = Object::new(SIZE).u64(at, array.at() as u64).i32(at + 12, 3);
            assert_eq!(action(m, world, base.at(), AlertSlotId(index)).unwrap(), AlertAction::CycleTradeNodes(Box::new([TradeNodeId(2), TradeNodeId(1)])));
        }
        assert_eq!(TradeNodeId(2).slot_index(), 2);
        data.set(NODE_COUNT, &2i32.to_le_bytes());
        assert_eq!(TradeNodeId::identify(m, world, nodes.at() + 2 * NODE_SIZE).unwrap(), None);
    }

    #[test]
    fn only_standard_slots_fit_the_mask() {
        assert_eq!(AlertSlotId::new(113).unwrap().index(), 113);
        assert_eq!(AlertSlotId::new(114), None);
        assert_eq!(AlertSlotId::new(256), None);
    }

    #[test]
    fn private_receivers_never_capture_live_icons() {
        PRIVATE.set(0x1000);
        let _scope = Evaluation;
        assert!(private(0x1000));
        assert!(!private(0x2000));
        assert!(!private(0));
    }

    #[test]
    fn dynamic_fleet_tooltip_and_targets_count_toward_publication_size() {
        let unit = MapUnitId { kind: super::super::MapUnitKind::Navy, id: 97 };
        let slot = AlertSlotId::new(0x4b).unwrap();
        let counts = TargetCounts { groups: 1, ..TargetCounts::default() };
        let row = Alert {
            slot,
            priority: 2,
            frame: 76,
            counts,
            count_text: counts.label().unwrap(),
            flags: [0; 4],
            decoration: Decoration::default(),
            instant: GameText::from_vec(b"Fleet".to_vec()).unwrap(),
            delayed: GameText::from_vec(b"Port".to_vec()).unwrap(),
            action: AlertAction::CycleUnits(Box::new([unit])),
        };
        let published = PublishedAlerts { active: Box::new([row]), tutorial: false };
        assert_eq!(published.variable_bytes(), size_of::<Alert>() + size_of::<MapUnitId>() + 10);
        assert!(published.get(AlertSlotId(0x4a)).is_none());
        assert_eq!(published.get(slot).unwrap().delayed.as_bytes(), b"Port");
    }
}
