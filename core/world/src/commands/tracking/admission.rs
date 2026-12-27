use super::*;
/// Submits an owned [`NativeCommand`] to `session` through `CSession::Post`
/// (`0x14ca2d0`) on the simulation thread (under exclusive world ownership).
///
/// - Transfers ownership to the session when `0x14ca2d0` admits the command.
/// - Destroys `command` locally when `0x14ca2d0` refuses it or when tracking
///   capacity (`MAX_TRACKED_TICKETS`) is full.
/// - Reports [`CommandSubmission::Posted`] **only** when `0x1580ff0` pushed an
///   incoming object into `session`'s local handler queue.
pub fn post_session_command(m: &Memory, session: GameSession, command: NativeCommand<'_>) -> GResult<CommandSubmission> {
    let session_addr = session.addr();
    let expected_handler = m.ptr(session_addr + SESSION_HANDLER)?;
    if expected_handler == 0 {
        command.destroy_locally()?;
        return Ok(CommandSubmission::Refused);
    }

    let ticket = CommandTicket(NEXT_TICKET.fetch_add(1, Ordering::Relaxed));
    let reserved = with_tracker(|tracker| {
        if tracker.used_capacity() >= MAX_TRACKED_TICKETS {
            return false;
        }
        tracker
            .active
            .insert(ticket, ActiveEntry { trace: CommandObjectTrace::default(), session: session_addr, stage: ActiveStage::Admitting, postponements: 0 });
        true
    });
    if !reserved {
        command.destroy_locally()?;
        return fail(Status::NotReady, "command tracking capacity exhausted");
    }

    post_reserved_command(m, session_addr, expected_handler, ticket, command)
}

#[derive(Debug)]
pub struct BatchCommandError {
    /// Completed submissions in order, including any tickets the caller must follow.
    pub committed: Vec<CommandSubmission>,
    /// Failure preparing the batch or posting the next command.
    pub error: Fail,
}

impl BatchCommandError {
    fn before_post(error: impl Into<Fail>) -> Self {
        Self { committed: Vec::new(), error: error.into() }
    }
}

/// Submits a batch of owned [`NativeCommand`]s (such as the up-to-four economy
/// slider commit commands) to `session` in order, reserving tracking capacity
/// for the entire batch upfront so a capacity limit refuses and locally destroys
/// the whole batch rather than admitting a partial prefix.
pub fn post_session_command_batch(m: &Memory, session: GameSession, commands: Vec<NativeCommand<'_>>) -> Result<Vec<CommandSubmission>, BatchCommandError> {
    if commands.is_empty() {
        return Ok(Vec::new());
    }
    let session_addr = session.addr();
    let expected_handler = m.ptr(session_addr + SESSION_HANDLER).map_err(BatchCommandError::before_post)?;
    if expected_handler == 0 {
        let count = commands.len();
        for cmd in commands {
            cmd.destroy_locally().map_err(BatchCommandError::before_post)?;
        }
        return Ok(vec![CommandSubmission::Refused; count]);
    }

    let tickets: Option<Vec<CommandTicket>> = with_tracker(|tracker| {
        if tracker.used_capacity().saturating_add(commands.len()) > MAX_TRACKED_TICKETS {
            return None;
        }
        let mut reserved = Vec::with_capacity(commands.len());
        for _ in 0..commands.len() {
            let ticket = CommandTicket(NEXT_TICKET.fetch_add(1, Ordering::Relaxed));
            tracker
                .active
                .insert(ticket, ActiveEntry { trace: CommandObjectTrace::default(), session: session_addr, stage: ActiveStage::Admitting, postponements: 0 });
            reserved.push(ticket);
        }
        Some(reserved)
    });
    let Some(tickets) = tickets else {
        for cmd in commands {
            cmd.destroy_locally().map_err(BatchCommandError::before_post)?;
        }
        return Err(BatchCommandError::before_post(Fail::new(Status::NotReady, "command tracking capacity exhausted")));
    };

    let mut submissions = Vec::with_capacity(commands.len());
    let mut iter = tickets.into_iter().zip(commands);
    while let Some((ticket, cmd)) = iter.next() {
        match post_reserved_command(m, session_addr, expected_handler, ticket, cmd) {
            Ok(sub) => submissions.push(sub),
            Err(err) => {
                for (rem_ticket, rem_cmd) in iter {
                    with_tracker(|tracker| {
                        tracker.active.remove(&rem_ticket);
                    });
                    let _ = rem_cmd.destroy_locally();
                }
                return Err(BatchCommandError { committed: submissions, error: err });
            }
        }
    }
    Ok(submissions)
}

fn post_reserved_command(
    m: &Memory,
    session_addr: usize,
    expected_handler: usize,
    ticket: CommandTicket,
    mut command: NativeCommand<'_>,
) -> GResult<CommandSubmission> {
    let orig_cmd = command.raw;
    let admission_depth = ADMISSION_STACK.with(|stack| {
        let mut s = stack.borrow_mut();
        let depth = s.len();
        s.push(PendingAdmission { ticket, expected_handler, orig_cmd, claimed_by_handler: false });
        depth
    });
    let post_depth = HANDLER_POST_STACK.with(|stack| stack.borrow().len());
    let _guard = AdmissionGuard { admission_depth, post_depth, orig_cmd };

    probes::thread_boundary(Boundary::MainSessionPost);
    let call_res = SESSION_POST_RAW.call(m, [session_addr, orig_cmd]);
    // The queue owns its incoming object as soon as the push returns.
    // Even a fault destroying the original cannot undo that push.
    let posted = with_tracker(|tracker| {
        if tracker.active.get(&ticket).is_some_and(|entry| entry.stage != ActiveStage::Admitting) || tracker.settled.contains_key(&ticket) {
            return true;
        }
        tracker.abort_unposted(ticket, orig_cmd);
        false
    });
    if posted {
        command.relinquish();
        if let Err(error) = call_res {
            log!("commands: session cleanup failed after posting ticket {}: {error}", ticket.get());
        }
        return Ok(CommandSubmission::Posted(ticket));
    }
    match call_res {
        Ok(ret) if (ret & 0xff) != 0 => {
            command.relinquish();
            Ok(CommandSubmission::Unqueued)
        }
        result => {
            // Handler entry transfers ownership of the original, even if a
            // different handler received it or the session call then faulted.
            let claimed = ADMISSION_STACK.with_borrow(|stack| stack.get(admission_depth).is_some_and(|frame| frame.claimed_by_handler));
            if claimed {
                command.relinquish();
            }
            result?;
            command.destroy_locally()?;
            Ok(CommandSubmission::Refused)
        }
    }
}

/// Parses, round-trip verifies (`read` + `came_back`, skipping `refused`'s pre-check),
/// and submits a written command to `session` through [`post_session_command`].
pub fn submit_written_command(m: &Memory, session: GameSession, written: &str) -> Result<CommandSubmission, Refused> {
    let command = NativeCommand::from_written(m, written)?;
    post_session_command(m, session, command).map_err(Refused::Game)
}

/// Constructs a native `click_custom_button` command (`0x998d0`) and submits it
/// to `session` through [`post_session_command`].
pub fn submit_custom_button_click(m: &Memory, session: GameSession, click: &ClickCustomButton) -> GResult<CommandSubmission> {
    let command = NativeCommand::click_custom_button(m, click)?;
    post_session_command(m, session, command)
}
