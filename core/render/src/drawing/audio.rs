//! Only the GUI steps voices and the playlist. Simulation sends named sounds
//! and evaluates country conditions without touching playback state.
use super::{animations::APP_SERVICES, publication::PublicationRoot, APP};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    hooked_memory,
    memory::Memory,
    mid_hook::MidContext,
    points::{GameFunction, Point},
};
use eu4_harmony_core_world::conditions::Scope;
use std::{
    cell::Cell,
    sync::{Arc, Mutex},
};

const UPDATE: usize = 0x16a3190;
const AUX_UPDATE: GameFunction<1> = GameFunction::at(0x16a5e30);
const EMITTERS_UPDATE: usize = 0x16aacf0;
const AUX: usize = 0xc8;
const MUSIC: usize = 0x10;
const EMITTERS: usize = 0x20;
pub(super) const LOOK_UP_SOUND: GameFunction<3> = GameFunction::at(0x16a32d0);
pub(super) const ACTIVE_VOICE: GameFunction<1> = GameFunction::at(0x5c3070);
pub(super) const PLAY_SOUND: usize = 0x16a7d00;
const PLAY_IF_INACTIVE: usize = 0x16a3790;
const REPLACE_ACTIVE_SOUND: usize = 0x5c3270;
const SOUND_NAME: usize = 0x10;
const MUSIC_DB: usize = 0x78;
const MUSIC_SEED: usize = 0x60;
const SONGS_BEGIN: usize = 0x68;
const SONGS_ENABLED: usize = 0x80;
const SONG_CHANCE: usize = 0x50;
const CHANCE_BASE: usize = 0x40;
const CHANCE_MODS: usize = 0x48;
const MOD_TRIGGERS: usize = 8;
const MOD_TRIGGER_COUNT: usize = 0x14;
const MOD_FACTOR: usize = 0x68;
const MOD_STRIDE: usize = 0xf0;
const CHANCE_PLAYS: usize = 0x68;

pub(super) fn guarded_rvas() -> [u32; 4] {
    [PLAY_SOUND as u32, PLAY_IF_INACTIVE as u32, ACTIVE_VOICE.rva() as u32, REPLACE_ACTIVE_SOUND as u32]
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x14c59a4, "48 8b 8b 48 03 00 00 48 8b 01 48 85 c0 74 5f", "Audio system in application services").uses(&[APP_SERVICES]),
        Point::keep(UPDATE, "48 85 c9 0f 84 29 01 00 00 55 48 83 ec 40", "Advance active voices"),
        Point::keep(0x14c5a01, "48 8b 8b c8 00 00 00", "Auxiliary audio system").uses(&[AUX]),
        Point::keep(AUX_UPDATE, "40 53 56 57 41 54 48 83 ec 28 48 8b 71 40", "Update auxiliary audio"),
        Point::keep(0x14c5a84, "48 8b 48 20 48 85 c9 74 0f 0f 28 ce e8 5b 52 1e 00", "3D audio emitters").uses(&[EMITTERS]),
        Point::keep(EMITTERS_UPDATE, "4c 8b dc 41 56 41 57 48 83 ec 68 48 8b 41 20", "Advance audio emitters"),
        Point::keep(0x14c5ae1, "48 8b 05 68 64 f6 00 48 8b 88 48 03 00 00 48 8b 49 10", "Music player").uses(&[APP, APP_SERVICES, MUSIC]),
        Point::keep(0x14c5af8, "48 8b 01 b2 01 ff 50 18", "Step the music player").uses(&[0x18]),
        Point::keep(LOOK_UP_SOUND, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 20 44 88 44 24 18", "Look up a sound by name"),
        Point::keep(0x16a7ad3, "0f 10 06 48 8d 53 10", "Inline sound name").uses(&[SOUND_NAME]),
        Point::replace_hook(ACTIVE_VOICE, "48 89 6c 24 18 56 48 83 ec 20", "Check for an active voice", &ACTIVE_VOICE_HOOK),
        Point::replace_hook(PLAY_SOUND, "48 8b c4 48 89 68 18 48 89 70 20 57 48 83 ec 50", "Play a named sound", &PLAY_SOUND_HOOK),
        Point::replace_hook(PLAY_IF_INACTIVE, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "Play an inactive sound", &PLAY_IF_INACTIVE_HOOK),
        Point::replace_hook(REPLACE_ACTIVE_SOUND, "48 89 6c 24 20 57 48 83 ec 40", "Replace matching voices", &REPLACE_ACTIVE_SOUND_HOOK),
        Point::replace_hook(0x149eb40, "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56 41 57", "Choose a weighted song", &PICK_WEIGHTED_SONG_HOOK),
        Point::keep(0x149eb60, "4c 8b 41 78 4d 85 c0 0f 84 37 08 00 00 69 51 60 fd 43 03 00", "Music database and random seed").uses(&[MUSIC_DB, MUSIC_SEED]),
        Point::keep(0x149ec74, "49 8b 40 70 49 2b 40 68 48 c1 f8 03", "Song list").uses(&[SONGS_BEGIN, SONGS_BEGIN + 8]),
        Point::keep(
            0x149ed47,
            "48 03 81 80 00 00 00 80 38 02 0f 8d e3 01 00 00 48 8b 41 68 48 8b 04 f0 48 89 45 18 48 8b 48 50",
            "Enabled songs and chance definitions",
        )
        .uses(&[SONGS_ENABLED, SONGS_BEGIN, SONG_CHANCE]),
        Point::keep(0x149ed8b, "44 8b 71 40 4c 8b 61 50 48 8b 71 48", "Base chance and modifiers").uses(&[CHANCE_BASE, CHANCE_MODS, CHANCE_MODS + 8]),
        Point::keep(0x149eda0, "48 8b 5e 08 48 63 46 14", "Song condition list").uses(&[MOD_TRIGGERS, MOD_TRIGGER_COUNT]),
        Point::keep(0x149edbc, "ff 50 30", "Evaluate a song condition").uses(&[0x30]),
        Point::keep(0x149edd6, "48 63 4e 68", "Song factor").uses(&[MOD_FACTOR]),
        Point::keep(0x149ee17, "48 81 c6 f0 00 00 00", "Advance to the next song modifier").uses(&[MOD_STRIDE]),
        Point::keep(0x149ee61, "48 8b 45 10 69 48 68 e8 03 00 00", "Number of plays").uses(&[CHANCE_PLAYS]),
    ]
}

pub(super) fn step_on_main(m: &Memory, dt: f32) -> Result<()> {
    let app = m.ptr(m.at(APP))?;
    if app == 0 {
        return Ok(());
    }
    let services = m.ptr(app + APP_SERVICES)?;
    if services == 0 {
        return Ok(());
    }
    let step = |target: usize, object: usize| {
        if object != 0 {
            let update: unsafe extern "C" fn(usize, f64) = unsafe { std::mem::transmute(m.at(target)) };
            unsafe { update(object, f64::from(dt)) };
        }
    };
    step(UPDATE, m.ptr(services)?);
    let aux = m.ptr(app + AUX)?;
    if aux != 0 {
        AUX_UPDATE.call(m, [aux])?;
    }
    step(EMITTERS_UPDATE, m.ptr(services + EMITTERS)?);
    let music = m.ptr(services + MUSIC)?;
    if music != 0 {
        m.call(m.vslot(music, 0x18)?, &[music, 1])?;
    }
    Ok(())
}

fn system(m: &Memory) -> Result<usize> {
    let app = m.ptr(m.at(APP))?;
    let services = if app == 0 { 0 } else { m.ptr(app + APP_SERVICES)? };
    if services == 0 {
        Ok(0)
    } else {
        m.ptr(services)
    }
}

fn lookup_sound_cstr(m: &Memory, system: usize, key: &[u8]) -> Result<usize> {
    let mut name = [0u8; 64];
    if key.len() >= name.len() || key.contains(&0) {
        return Err("invalid sound name".into());
    }
    name[..key.len()].copy_from_slice(key);
    LOOK_UP_SOUND.call(m, [system, name.as_ptr() as usize, usize::from(key != b"navy_click")])
}

pub fn play_named_sound_once(m: &Memory, name: &[u8]) -> Result<bool> {
    let audio = system(m)?;
    if audio == 0 {
        return Ok(false);
    }
    let mut sound = lookup_sound_cstr(m, audio, name)?;
    let name = if sound == 0 && name == b"navy_click" {
        sound = lookup_sound_cstr(m, audio, b"boat_click")?;
        b"boat_click".as_slice()
    } else {
        name
    };
    if sound == 0 || ACTIVE_VOICE.call(m, [sound])? as u8 != 0 {
        return Ok(false);
    }
    play_named(m, name)
}

pub(super) fn click(m: &Memory) -> Result<()> {
    play_named(m, b"click").map(|_| ())
}

fn play_named(m: &Memory, name: &[u8]) -> Result<bool> {
    let item = QueuedSound { name: name.to_vec(), looped: false, volume_bits: 1f32.to_bits(), fade_in_bits: 0, mode: SoundMode::Always };
    item.play(m)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SoundMode {
    Always,
    IfInactive,
    ReplaceActive,
}

pub(super) struct QueuedSound {
    name: Vec<u8>,
    looped: bool,
    volume_bits: u32,
    fade_in_bits: u32,
    mode: SoundMode,
}

impl QueuedSound {
    pub(super) fn play(self, m: &Memory) -> Result<bool> {
        let audio = system(m)?;
        if audio == 0 {
            return Ok(false);
        }
        let sound = lookup_sound_cstr(m, audio, &self.name)?;
        if sound == 0 {
            return Ok(false);
        }
        let volume = f32::from_bits(self.volume_bits);
        if self.mode == SoundMode::ReplaceActive {
            let play: unsafe extern "C" fn(usize, usize, f32) = unsafe { std::mem::transmute(m.at(REPLACE_ACTIVE_SOUND)) };
            unsafe { play(sound, 0, volume) };
        } else {
            let target = if self.mode == SoundMode::IfInactive { PLAY_IF_INACTIVE } else { PLAY_SOUND };
            let play: unsafe extern "C" fn(usize, usize, u32, f32, f32) = unsafe { std::mem::transmute(m.at(target)) };
            unsafe { play(audio, sound, u32::from(self.looped), volume, f32::from_bits(self.fade_in_bits)) };
        }
        Ok(true)
    }
}

thread_local! {
    static SIM_CHECKED_INACTIVE:Cell<Option<Vec<u8>>> = const {Cell::new(None)};
}

fn read_sound_name(m: &Memory, sound: usize) -> Option<Vec<u8>> {
    if sound == 0 {
        return None;
    }
    let mut bytes = [0; 64];
    m.read_into(sound + SOUND_NAME, &mut bytes).ok()?;
    let name = &bytes[..bytes.iter().position(|b| *b == 0)?];
    (!name.is_empty()).then(|| name.to_vec())
}

fn defer_sound() -> bool {
    !super::on_main() && super::panels::uses_ordered_inputs()
}

fn enqueue(ctx: &mut MidContext, mode: SoundMode) {
    let checked = SIM_CHECKED_INACTIVE.take();
    let replace = mode == SoundMode::ReplaceActive;
    let asset = if replace { ctx.rcx } else { ctx.rdx };
    ctx.rax = 0;
    if let Some(name) = read_sound_name(&hooked_memory(), asset) {
        let mode = if mode == SoundMode::Always && checked.as_ref() == Some(&name) { SoundMode::IfInactive } else { mode };
        let volume_bits = ctx.xmm_f32(if replace { 2 } else { 3 }).to_bits();
        let fade_in_bits = if replace { 0 } else { unsafe { *(ctx.stack_addr(0x28) as *const u32) } };
        super::gui_queue::sound(QueuedSound { name, looped: !replace && ctx.r8 as u8 != 0, volume_bits, fade_in_bits, mode });
    }
}

replace_hook! {
    ACTIVE_VOICE_HOOK(ctx) => {
        if !defer_sound() {return Replace::Original;}
        SIM_CHECKED_INACTIVE.set(read_sound_name(&hooked_memory(),ctx.rcx));
        ctx.rax=0;
        Replace::Return
    }
}
replace_hook! {
    PLAY_SOUND_HOOK(ctx) => {
        if !defer_sound() {return Replace::Original;}
        enqueue(ctx,SoundMode::Always);
        Replace::Return
    }
}
replace_hook! {
    PLAY_IF_INACTIVE_HOOK(ctx) => {
        if !defer_sound() {return Replace::Original;}
        enqueue(ctx,SoundMode::IfInactive);
        Replace::Return
    }
}
replace_hook! {
    REPLACE_ACTIVE_SOUND_HOOK(ctx) => {
        if !defer_sound() {return Replace::Original;}
        enqueue(ctx,SoundMode::ReplaceActive);
        Replace::Return
    }
}

struct SongFactors {
    root: PublicationRoot,
    month: i32,
    db: usize,
    factors: Arc<[u32]>,
}
impl SongFactors {
    fn matches(&self, root: PublicationRoot, month: i32) -> bool {
        self.root == root && self.month == month
    }
}

static FACTORS: Mutex<Option<SongFactors>> = Mutex::new(None);

pub(super) fn reset() {
    *FACTORS.lock().unwrap() = None;
    SIM_CHECKED_INACTIVE.set(None);
}

fn songs(m: &Memory, db: usize) -> Result<std::ops::Range<usize>> {
    let begin = m.ptr(db + SONGS_BEGIN)?;
    let end = m.ptr(db + SONGS_BEGIN + 8)?;
    if end < begin || !(end - begin).is_multiple_of(8) {
        return Err("invalid song list".into());
    }
    Ok(begin..end)
}

fn song_factor(m: &Memory, chance: usize, scope: &mut Scope<'_>) -> Result<u32> {
    let mut factor = i64::from(m.i32(chance + CHANCE_BASE)?);
    let begin = m.ptr(chance + CHANCE_MODS)?;
    let end = m.ptr(chance + CHANCE_MODS + 8)?;
    'modifier: for at in (begin..end).step_by(MOD_STRIDE) {
        let triggers = m.ptr(at + MOD_TRIGGERS)?;
        for i in 0..m.i32(at + MOD_TRIGGER_COUNT)? {
            let trigger = m.ptr(triggers + i as usize * 8)?;
            if m.call(m.vslot(trigger, 0x30)?, &[trigger, scope.address()])? as u8 == 0 {
                continue 'modifier;
            }
        }
        factor = i64::from(m.i32(at + MOD_FACTOR)?) * factor / 1000;
        if factor == 0 {
            break;
        }
        // The native unsigned range check ends evaluation on overflow.
        if (factor as u32).wrapping_add(0x493e0) > 0x3b9f5de0 {
            return Ok(50_000);
        }
    }
    Ok(factor.clamp(0, 50_000) as u32)
}

pub(super) fn publish(m: &Memory, root: PublicationRoot, date: i32) -> Result<()> {
    let month = date / 32;
    if FACTORS.lock().unwrap().as_ref().is_some_and(|f| f.matches(root, month)) {
        return Ok(());
    }
    let app = m.ptr(m.at(APP))?;
    if app == 0 {
        return Ok(());
    }
    let services = m.ptr(app + APP_SERVICES)?;
    if services == 0 {
        return Ok(());
    }
    let music = m.ptr(services + MUSIC)?;
    if music == 0 {
        return Ok(());
    }
    let db = m.ptr(music + MUSIC_DB)?;
    if db == 0 {
        return Ok(());
    }
    let mut scope = root.viewer.acting_country().map(|tag| Scope::new(m, tag, 0)).transpose().map_err(|e| format!("{e:?}"))?;
    let mut factors = Vec::new();
    for slot in songs(m, db)?.step_by(8) {
        factors.push(if let Some(scope) = scope.as_mut() { song_factor(m, m.ptr(m.ptr(slot)? + SONG_CHANCE)?, scope)? } else { 50_000 });
    }
    *FACTORS.lock().unwrap() = Some(SongFactors { root, month, db, factors: factors.into() });
    Ok(())
}

fn advance_seed(m: &Memory, music: usize) -> Result<i32> {
    let next = |seed: u32| seed.wrapping_mul(0x343fd).wrapping_add(0x269ec3);
    let first = next(m.u32(music + MUSIC_SEED)?);
    let second = next(first);
    m.write(music + MUSIC_SEED, &second.to_le_bytes())?;
    Ok((((second >> 16) & 0x7fff) * 0x8000 + ((first >> 16) & 0x7fff)) as i32)
}

fn weight(factor: u32, plays: i32) -> i32 {
    let denom = i64::from(plays) * 1000 * 1000 / 10_000 + 1000;
    if denom <= 0 {
        return 0;
    }
    let f = i64::from(factor);
    (f * f / 1000 * 1000 / denom) as i32
}

fn pick_weighted_song(m: &Memory, music: usize) -> Result<usize> {
    let db = m.ptr(music + MUSIC_DB)?;
    if db == 0 {
        return Ok(0);
    }
    advance_seed(m, music)?;
    let factors = FACTORS.lock().unwrap().as_ref().filter(|f| f.db == db).map(|f| f.factors.clone());
    let enabled = m.ptr(db + SONGS_ENABLED)?;
    let mut total = 0i32;
    let mut candidates = Vec::new();
    for (i, slot) in songs(m, db)?.step_by(8).enumerate() {
        if m.u8(enabled + i)? >= 2 {
            continue;
        }
        let factor = factors.as_deref().and_then(|f| f.get(i)).copied().unwrap_or(50_000);
        let song = m.ptr(slot)?;
        let chance = m.ptr(song + SONG_CHANCE)?;
        let w = weight(factor, m.i32(chance + CHANCE_PLAYS)?);
        if w > 0 {
            total = total.wrapping_add(w);
            candidates.push((song, total));
        }
    }
    if total <= 0 {
        return Ok(0);
    }
    let pick = advance_seed(m, music)? % total;
    Ok(candidates.into_iter().find(|(_, sum)| *sum > pick).map_or(0, |(song, _)| song))
}

replace_hook! {
    PICK_WEIGHTED_SONG_HOOK(ctx) => {
        if !super::on_main() || !super::panels::uses_ordered_inputs() {return Replace::Original;}
        ctx.rax=pick_weighted_song(&hooked_memory(),ctx.rcx).unwrap_or_else(|e|{
            log_once!("drawing: could not select a song: {e}");
            0
        });
        Replace::Return
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    #[test]
    fn sound_names_preserve_game_bytes_and_reject_empty_names() {
        let m = &Memory { base: 0 };
        let asset = Object::new(SOUND_NAME + 64);
        assert_eq!(read_sound_name(m, asset.at()), None);
        for name in [b"caf\xe9".as_slice(), b"\xe5\xa4\xa7W"] {
            m.write(asset.at() + SOUND_NAME, name).unwrap();
            assert_eq!(read_sound_name(m, asset.at()).as_deref(), Some(name));
        }
    }

    #[test]
    fn song_factors_expire_on_revision_or_month_change() {
        use crate::drawing::publication::{Revision, SessionId, Viewer, ViewerSerial, WorldIncarnation};
        let root = PublicationRoot {
            session: SessionId::FIRST,
            incarnation: WorldIncarnation::new(1),
            viewer: Viewer::Player(eu4_harmony_core_world::Tag(1)),
            viewer_serial: ViewerSerial::new(1),
            revision: Revision::new(1),
        };
        let cached = SongFactors { root, month: 3, db: 1, factors: Arc::from([1000]) };
        assert!(cached.matches(root, 3));
        assert!(!cached.matches(root, 4));
        assert!(!cached.matches(PublicationRoot { revision: Revision::new(2), ..root }, 3));
    }

    #[test]
    fn sound_names_copy_up_to_the_last_byte_before_the_terminator() {
        let image = Image::new();
        let m = image.memory();
        let asset = Object::new(SOUND_NAME + 64);
        m.write(asset.at() + SOUND_NAME, &[b'x'; 63]).unwrap();
        let name = read_sound_name(m, asset.at()).unwrap();
        m.write(asset.at() + SOUND_NAME + 63, b"x").unwrap();
        assert_eq!(name, [b'x'; 63]);
        assert_eq!(read_sound_name(m, asset.at()), None);
    }

    #[test]
    fn weighted_shuffle_skips_disabled_songs_and_advances_only_one_pair_without_candidates() {
        let image = Image::new();
        let m = image.memory();
        let chance = Object::new(0x80);
        let song = Object::new(0x60).u64(SONG_CHANCE, chance.at() as u64);
        let list = Object::new(16).u64(8, song.at() as u64);
        let enabled = Object::new(8).u64(0, 0x202);
        let db = Object::new(0x90).u64(SONGS_ENABLED, enabled.at() as u64).u64(SONGS_BEGIN, list.at() as u64).u64(SONGS_BEGIN + 8, (list.at() + 16) as u64);
        let music = Object::new(0x80).u64(MUSIC_DB, db.at() as u64);
        assert_eq!(pick_weighted_song(m, music.at()).unwrap(), 0);
        assert_eq!(m.u32(music.at() + MUSIC_SEED).unwrap(), 505908858);
        m.write(enabled.at() + 1, &[1]).unwrap();
        assert_eq!(pick_weighted_song(m, music.at()).unwrap(), song.at());
        assert_eq!(m.u32(music.at() + MUSIC_SEED).unwrap(), 773150046);
        assert_eq!(weight(50_000, 10), 1_250_000);
        assert_eq!(weight(1000, -10), 0);
    }
}
