use super::*;
/// Scoped linear ownership of an unposted native `CCommand*` on the game's heap.
///
/// Dropping a `NativeCommand` destroys it locally through its virtual deleting
/// destructor (`vtable[+0x0](cmd, 1)`). Passing it to [`post_session_command`]
/// transfers ownership to `CSession::Post` (`0x14ca2d0`) on admission and
/// destroys it locally on refusal.
#[must_use = "an unposted NativeCommand is destroyed locally on drop; pass it to post_session_command"]
pub struct NativeCommand<'m> {
    pub(in crate::commands) m: &'m Memory,
    pub(in crate::commands) raw: usize,
}

/// Until construction succeeds only the storage belongs to us. After that
/// the virtual deleting destructor owns all nested command data as well.
pub(in crate::commands) struct CommandStorage<'m> {
    m: &'m Memory,
    pub(in crate::commands) raw: usize,
    size: usize,
}

impl<'m> CommandStorage<'m> {
    pub(in crate::commands) fn allocate(m: &'m Memory, size: usize) -> GResult<Self> {
        let raw = game_heap::new(m, size)?;
        if raw == 0 {
            return fail(Status::Unavailable, "cannot allocate game command");
        }
        Ok(Self { m, raw, size })
    }

    pub(in crate::commands) fn constructed(mut self, address: usize) -> GResult<NativeCommand<'m>> {
        if address != self.raw {
            return fail(Status::Unavailable, "unexpected command constructor result");
        }
        Ok(NativeCommand { m: self.m, raw: std::mem::take(&mut self.raw) })
    }
}

impl Drop for CommandStorage<'_> {
    fn drop(&mut self) {
        if self.raw != 0 {
            if let Err(error) = game_heap::delete(self.m, self.raw, self.size) {
                log!("commands: failed to free command storage: {error}");
            }
        }
    }
}

impl<'m> NativeCommand<'m> {
    /// Keep ownership of raw storage until the game's constructor returns it.
    pub(crate) fn construct(m: &'m Memory, size: usize, init: impl FnOnce(usize) -> eu4_harmony_core_base::Result<usize>) -> GResult<Self> {
        let storage = CommandStorage::allocate(m, size)?;
        let command = init(storage.raw)?;
        storage.constructed(command)
    }

    pub(crate) fn post_untracked(mut self, session: GameSession) -> eu4_harmony_core_base::Result<usize> {
        probes::thread_boundary(Boundary::MainSessionPost);
        let result = SESSION_POST_RAW.call(self.m, [session.addr(), self.raw])?;
        if result as u8 != 0 {
            self.relinquish();
        }
        Ok(result)
    }

    /// The game constructs this command inline with the opposing leader as its second tag.
    pub(crate) fn assume_leadership(m: &'m Memory, actor: Tag, opponent: Tag) -> GResult<Self> {
        Self::two_countries(m, LEADERSHIP_CLASS, 0x35b6, actor, opponent)
    }

    /// These inline constructors use the same command header. The caller
    /// supplies the countries in the order read by that command's class.
    pub(crate) fn two_countries(m: &'m Memory, class: usize, opcode: u32, first: Tag, second: Tag) -> GResult<Self> {
        Self::country_command(m, class, opcode, first, second, None)
    }

    pub(crate) fn three_countries(m: &'m Memory, class: usize, opcode: u32, first: Tag, second: Tag, third: Tag) -> GResult<Self> {
        Self::country_command(m, class, opcode, first, second, Some(third))
    }

    fn country_command(m: &'m Memory, class: usize, opcode: u32, first: Tag, second: Tag, third: Option<Tag>) -> GResult<Self> {
        let size = THIRD_COUNTRY + usize::from(third.is_some()) * size_of::<u64>();
        let storage = CommandStorage::allocate(m, size)?;
        let at = storage.raw;
        let mut bytes = [0u8; THIRD_COUNTRY + size_of::<u64>()];
        bytes[..8].copy_from_slice(&m.at(class).to_le_bytes());
        bytes[8..12].copy_from_slice(&0x165u32.to_le_bytes());
        bytes[0x30] = 15;
        bytes[0x38..0x3c].fill(255);
        bytes[0x44..0x48].copy_from_slice(&opcode.to_le_bytes());
        bytes[0x48..0x4a].fill(255);
        bytes[0x50..0x58].copy_from_slice(&first.0.to_le_bytes());
        bytes[0x58..THIRD_COUNTRY].copy_from_slice(&second.0.to_le_bytes());
        if let Some(tag) = third {
            bytes[THIRD_COUNTRY..].copy_from_slice(&tag.0.to_le_bytes());
        }
        m.write(at, &bytes[..size])?;
        storage.constructed(at)
    }

    /// Playing as a released colony posts a distinct command after release.
    pub fn control_colony(m: &'m Memory, session: GameSession, colony: Tag) -> GResult<Self> {
        let sender = session.sender(m)?;
        let storage = CommandStorage::allocate(m, COLONY_ORDER_BASE + 1)?;
        let cmd = CONTROL_COLONY.target().call(m, [storage.raw, colony.0 as usize, sender as usize, 0, 1, 0])?;
        storage.constructed(cmd)
    }

    pub(crate) fn create_client_state(
        m: &'m Memory,
        actor: Tag,
        province: crate::Province,
        name: &[u8],
        government: u32,
        local_dynasty: bool,
    ) -> GResult<Self> {
        let storage = CommandStorage::allocate(m, CLIENT_SIZE)?;
        let provinces = [province.addr()];
        let first = provinces.as_ptr() as usize;
        let end = first + size_of_val(&provinces);
        let vector = [first, end, end];
        let cmd = game_string::with_string(m, name, |s| {
            CREATE_CLIENT.target().call(m, [storage.raw, actor.0 as usize, vector.as_ptr() as usize, s, s, government as usize, local_dynasty as usize])
        })?;
        storage.constructed(cmd)
    }

    pub(crate) fn trading_city(m: &'m Memory, actor: Tag, province: crate::Province, name: &[u8]) -> GResult<Self> {
        let storage = CommandStorage::allocate(m, CITY_SIZE)?;
        let cmd = game_string::with_string(m, name, |s| CREATE_CITY.target().call(m, [storage.raw, actor.0 as usize, province.addr(), s, s]))?;
        storage.constructed(cmd)
    }

    pub fn ai_preferences(m: &'m Memory, actor: Tag, preferences: &[u8; 0x54]) -> GResult<Self> {
        let storage = CommandStorage::allocate(m, 0xb0)?;
        let cmd = GameFunction::<3>::at(0x2af6f0).call(m, [storage.raw, actor.0 as usize, preferences.as_ptr() as usize])?;
        storage.constructed(cmd)
    }
    /// Constructs a native `CCommand*` from its written form through the game's
    /// factory and text reader, verifying every given field round-trips via
    /// `came_back` while skipping `refused`'s extra `+0x40` check.
    pub fn from_written(m: &'m Memory, written: &str) -> Result<Self, Refused> {
        let given = Written::parse(written).map_err(Refused::Unread)?;
        read_verified(m, written, &given)
    }

    /// Constructs a native `CClickCustomButtonCommand` (`0x998d0`, `0x88` bytes)
    /// on the game's heap. The native constructor consumes and destroys its
    /// temporary `std::string` argument via `0x95660`.
    pub fn click_custom_button(m: &'m Memory, click: &ClickCustomButton) -> GResult<Self> {
        click.button_name.validate()?;
        let name_bytes = click.button_name.as_bytes();
        let block = CommandStorage::allocate(m, CLICK_CUSTOM_BUTTON_SIZE)?;
        let mut temp_name = Object::<{ game_string::OBJECT }>::new();
        temp_name.set(game_string::CAPACITY, &(game_string::INLINE as u64).to_le_bytes());
        let name_at = temp_name.at();
        let populated = if name_bytes.len() <= game_string::INLINE {
            unsafe { game_string::set_inline(name_at as *mut u8, name_bytes) };
            Ok(())
        } else {
            game_string::append_checked(m, name_at, name_bytes)
        };
        if let Err(e) = populated {
            let _ = game_string::destroy_checked(m, name_at);
            return Err(e.into());
        }
        // `0x998d0` copies `name_at` into `block + 0x60` and calls `0x95660(name_at)`
        // before returning, consuming the temporary string.
        let raw = MAKE_CLICK_CUSTOM_BUTTON
            .call(m, [block.raw, click.from.0 as usize, name_at, click.target_country.0 as usize, click.province.to_raw() as u32 as usize])?;
        block.constructed(raw)
    }

    /// Destroys this command locally via `vtable[+0x0](cmd, 1)`.
    pub fn destroy_locally(mut self) -> GResult<()> {
        self.destroy_owned()
    }

    pub(super) fn destroy_owned(&mut self) -> GResult<()> {
        if self.raw != 0 {
            // Drop can retry a failed lookup. Once the destructor starts it
            // may free the command even if the call subsequently faults.
            let destructor = self.m.vslot(self.raw, DESTROY)?;
            let raw = std::mem::take(&mut self.raw);
            self.m.call(destructor, &[raw, FREE])?;
        }
        Ok(())
    }

    pub(super) fn relinquish(&mut self) {
        self.raw = 0;
    }
}

impl Drop for NativeCommand<'_> {
    fn drop(&mut self) {
        if let Err(e) = self.destroy_owned() {
            log!("commands: failed to destroy unposted native command: {}", e.message);
        }
    }
}
