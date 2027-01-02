use super::*;
#[test]
fn invalid_click_names_are_rejected_before_allocating_on_the_game_heap() {
    static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);
    extern "C" fn count_new(_size: usize) -> usize {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        0
    }
    let image = Image::new();
    image.function(game_heap::NEW.rva(), count_new as *const ());
    let from = sample_tag(b"FRA", 1, true);
    for name in [Vec::new(), b"bad\0name".to_vec(), vec![b'x'; MAX_SCRIPTED_NAME_LEN + 1]] {
        let click = ClickCustomButton::for_host(from, name, from, ScriptedProvince::NONE);
        let err = NativeCommand::click_custom_button(image.memory(), &click).err().unwrap();
        assert_eq!(err.status, Status::InvalidArgument);
    }
    assert_eq!(ALLOCATIONS.load(Ordering::Relaxed), 0);
}

#[test]
fn click_custom_button_constructor_consumes_its_string_and_applies_target_fallback() {
    let _guard = crate::economy::ECON_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    static CONSUMED_STRINGS: AtomicUsize = AtomicUsize::new(0);
    static CAPTURED_NAME_LEN: AtomicUsize = AtomicUsize::new(0);
    static CAPTURED_PROVINCE: AtomicUsize = AtomicUsize::new(0);
    static CAPTURED_TARGET: AtomicU64 = AtomicU64::new(0);

    extern "C" fn fake_new(size: usize) -> usize {
        assert_eq!(size, CLICK_CUSTOM_BUTTON_SIZE);
        Box::into_raw(vec![0u64; size / 8].into_boxed_slice()) as *mut u64 as usize
    }
    extern "C" fn fake_delete(ptr: usize, size: usize) -> usize {
        let words = size / 8;
        unsafe { drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr as *mut u64, words))) };
        0
    }
    extern "C" fn fake_str_destroy(s: usize) -> usize {
        CONSUMED_STRINGS.fetch_add(1, Ordering::SeqCst);
        crate::test_strings::destroy(s)
    }
    extern "C" fn fake_make_click(cmd: usize, from: usize, name_str: usize, target: usize, province: usize) -> usize {
        let text = unsafe { game_string::text(name_str as *const u8) };
        if text.len() == 4 {
            assert_eq!(text, b"caf\xe9");
        }
        CAPTURED_NAME_LEN.store(text.len(), Ordering::SeqCst);
        CAPTURED_TARGET.store(target as u64, Ordering::SeqCst);
        CAPTURED_PROVINCE.store(province as u32 as usize, Ordering::SeqCst);
        // Native `0x998d0` destroys `name_str` before returning.
        fake_str_destroy(name_str);
        let _ = from;
        cmd
    }
    extern "C" fn fake_click_dtor(cmd: usize, flags: usize) -> usize {
        if (flags & 1) != 0 {
            fake_delete(cmd, CLICK_CUSTOM_BUTTON_SIZE);
        }
        0
    }

    let fra = sample_tag(b"FRA", 12, true);
    let eng = sample_tag(b"ENG", 19, true);
    let none = sample_tag(b"---", 0, false);

    // Fallback rule: `from` becomes `target_country` ONLY when both target_country and province are absent.
    let p_fallback = ClickCustomButton::for_host(fra, "btn_short", none, ScriptedProvince::NONE);
    assert_eq!(p_fallback.target_country, fra);
    assert_eq!(p_fallback.province.to_raw(), -1);

    let p_country = ClickCustomButton::for_host(fra, "btn_short", eng, ScriptedProvince::NONE);
    assert_eq!(p_country.target_country, eng);

    let p_prov = ClickCustomButton::for_host(fra, "btn_short", none, ScriptedProvince::some(183));
    assert_eq!(p_prov.target_country, none);
    assert_eq!(p_prov.province.to_raw(), 183);

    let image = Image::new();
    crate::test_strings::install(&image);
    image
        .function(game_heap::NEW.rva(), fake_new as *const ())
        .function(game_heap::DELETE.rva(), fake_delete as *const ())
        .function(game_string::DESTROY_AT.rva(), fake_str_destroy as *const ())
        .function(MAKE_CLICK_CUSTOM_BUTTON.rva(), fake_make_click as *const ());
    let m = image.memory();

    CONSUMED_STRINGS.store(0, Ordering::SeqCst);
    let native_cmd = NativeCommand::click_custom_button(m, &p_prov).unwrap();
    let vtable = TestObject::new(0x60).u64(DESTROY, fake_click_dtor as *const () as usize as u64);
    unsafe { *(native_cmd.raw as *mut usize) = vtable.at() };

    assert_eq!(CONSUMED_STRINGS.load(Ordering::SeqCst), 1, "native 0x998d0 consumes its string once");
    assert_eq!(CAPTURED_NAME_LEN.load(Ordering::SeqCst), "btn_short".len());
    assert_eq!(CAPTURED_TARGET.load(Ordering::SeqCst), none.0);
    assert_eq!(CAPTURED_PROVINCE.load(Ordering::SeqCst) as i32, 183);
    native_cmd.destroy_locally().unwrap();

    // Also test a > 15-byte heap-allocated button name (`append_checked` path):
    let long_name = "select_current_branch_batch_1_missions";
    let p_long = ClickCustomButton::for_host(fra, long_name, none, ScriptedProvince::NONE);
    let native_long = NativeCommand::click_custom_button(m, &p_long).unwrap();
    unsafe { *(native_long.raw as *mut usize) = vtable.at() };
    assert_eq!(CONSUMED_STRINGS.load(Ordering::SeqCst), 2);
    assert_eq!(CAPTURED_NAME_LEN.load(Ordering::SeqCst), long_name.len());
    assert_eq!(CAPTURED_TARGET.load(Ordering::SeqCst), fra.0);
    native_long.destroy_locally().unwrap();

    let raw = ClickCustomButton::exact(fra, b"caf\xe9", eng, ScriptedProvince::NONE);
    let native = NativeCommand::click_custom_button(m, &raw).unwrap();
    unsafe { *(native.raw as *mut usize) = vtable.at() };
    assert_eq!(CAPTURED_NAME_LEN.load(Ordering::SeqCst), 4);
    native.destroy_locally().unwrap();
}

#[test]
fn from_written_verifies_round_trip_without_invoking_command_pre_check_and_mid_hooks_settle_cleanly() {
    use crate::commands::{
        CHECK, END_READER, MAKE, READER, READER_TOKEN, READ_BLOCK, READ_TOKEN, TEXT_TOKENIZER_DESTROY, TOKENIZER, TOKENS_LAST, TOKENS_READY, TOKEN_NAMES, TYPE,
        WRITE_BLOCK, WRITE_KEY,
    };
    use eu4_harmony_core_native::objects::MemoryStream;

    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    reset_tracker_for_test();
    DESTROYED_COUNT.store(0, Ordering::SeqCst);

    static CHECK_CALLS: AtomicUsize = AtomicUsize::new(0);
    thread_local! {
        static WRITE_BACK_TEXT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        static CURRENT_CMD_PTR: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    extern "C" fn forbidden_pre_check(_cmd: usize) -> usize {
        CHECK_CALLS.fetch_add(1, Ordering::SeqCst);
        0
    }
    extern "C" fn fake_cmd_type(_cmd: usize) -> usize {
        1
    }
    extern "C" fn fake_noop() -> usize {
        0
    }
    extern "C" fn fake_read_token(reader: usize) -> usize {
        unsafe { *((reader + READER_TOKEN) as *mut u32) = 1 };
        0
    }
    extern "C" fn fake_make_cmd(_factory: usize, _reader: usize, token: usize) -> usize {
        if token == 1 {
            CURRENT_CMD_PTR.with(|c| c.get())
        } else {
            0
        }
    }
    extern "C" fn fake_write_key(_writer: usize, _token: usize) -> usize {
        0
    }
    extern "C" fn fake_write_block(_cmd: usize, writer: usize) -> usize {
        let stream = unsafe { *((writer + 0x10) as *const usize) };
        let vec_ptr = unsafe { *((stream + MemoryStream::GROWING) as *const *mut [usize; 3]) };
        WRITE_BACK_TEXT.with(|b| {
            let data = b.borrow();
            // Leave `[0, 0, 0]` when empty; point `[start, end, 0]` so `free_vector` sees capacity 0?
            // `free_vector` checks `vector[0] != 0` and frees `(vector[0], vector[2] - vector[0])`,
            // so allocate via `fake_heap_new`!
            let buf = Box::into_raw(data.clone().into_boxed_slice()) as *mut u8 as usize;
            unsafe { *vec_ptr = [buf, buf + data.len(), buf + data.len()] };
        });
        0
    }
    extern "C" fn fake_heap_delete(ptr: usize, size: usize) -> usize {
        unsafe { drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr as *mut u8, size))) };
        0
    }

    let cmd_vtable = TestObject::new(0x60)
        .u64(DESTROY, fake_cmd_destroy as *const () as usize as u64)
        .u64(WRITE_BLOCK, fake_write_block as *const () as usize as u64)
        .u64(READ_BLOCK, fake_noop as *const () as usize as u64)
        .u64(CHECK, forbidden_pre_check as *const () as usize as u64)
        .u64(TYPE, fake_cmd_type as *const () as usize as u64);
    let cmd_instance = build_fake_cmd(&cmd_vtable);
    CURRENT_CMD_PTR.with(|c| c.set(cmd_instance.at()));

    let image = Image::new();
    image
        .u64(TOKENS_READY, 1)
        .i32(TOKENS_LAST, 4)
        .u64(TOKEN_NAMES, 0)
        .function(TOKENIZER.rva(), fake_noop as *const ())
        .function(TEXT_TOKENIZER_DESTROY.rva(), fake_noop as *const ())
        .function(READER.rva(), fake_noop as *const ())
        .function(END_READER.rva(), fake_noop as *const ())
        .function(READ_TOKEN.rva(), fake_read_token as *const ())
        .function(MAKE.rva(), fake_make_cmd as *const ())
        .function(WRITE_KEY.rva(), fake_write_key as *const ())
        .function(game_heap::DELETE.rva(), fake_heap_delete as *const ());
    let m = image.memory();

    // 1. Round-trip passes (`read` + `came_back`) WITHOUT calling `+0x40` `CHECK`!
    CHECK_CALLS.store(0, Ordering::SeqCst);
    WRITE_BACK_TEXT.with(|b| *b.borrow_mut() = br#"go_bankrupt={ tickstamp=0 country="FRA" }"#.to_vec());
    let valid_cmd = NativeCommand::from_written(m, r#"go_bankrupt={ country="FRA" }"#).expect("round-trip must pass");
    assert_eq!(CHECK_CALLS.load(Ordering::SeqCst), 0, "NativeCommand::from_written must skip pre-check");
    // Prevent `Drop` from freeing our stack `TestObject` check counter unexpectedly before checking:
    valid_cmd.destroy_locally().unwrap();
    assert_eq!(DESTROYED_COUNT.load(Ordering::SeqCst), 1);

    // 2. Round-trip mismatch destroys locally and returns `Refused::Unread`:
    WRITE_BACK_TEXT.with(|b| *b.borrow_mut() = br#"go_bankrupt={ country="HAB" }"#.to_vec());
    let err = NativeCommand::from_written(m, r#"go_bankrupt={ country="FRA" }"#).err().expect("mismatch must fail");
    assert!(matches!(err, Refused::Unread(_)));
    assert_eq!(CHECK_CALLS.load(Ordering::SeqCst), 0);
    assert_eq!(DESTROYED_COUNT.load(Ordering::SeqCst), 2, "mismatched command must be destroyed locally");

    image.function(WRITE_KEY.rva(), eu4h_test_access_violation as *const ());
    let err = NativeCommand::from_written(m, r#"go_bankrupt={ country="FRA" }"#).err().unwrap();
    assert!(matches!(err, Refused::Game(_)));
    assert_eq!(DESTROYED_COUNT.load(Ordering::SeqCst), 3);
    assert_eq!(LAST_DESTROYED_CMD.load(Ordering::SeqCst), cmd_instance.at());

    // A completed command must already have an owner if reader or
    // tokenizer cleanup fails before the factory result can be returned.
    for (index, cleanup) in [END_READER.rva(), TEXT_TOKENIZER_DESTROY.rva()].into_iter().enumerate() {
        image.function(cleanup, eu4h_test_access_violation as *const ());
        let err = NativeCommand::from_written(m, r#"go_bankrupt={ country="FRA" }"#).err().unwrap();
        assert!(matches!(err, Refused::Game(_)));
        assert_eq!(DESTROYED_COUNT.load(Ordering::SeqCst), 4 + index);
        image.function(cleanup, fake_noop as *const ());
    }

    // 3. Exercise the `LOCAL_CLEAR_EXEC_LIST` observer:
    let handler = TestObject::new(0x130);
    let session_obj = TestObject::new(0x850).u64(SESSION_HANDLER, handler.at() as u64);
    let session = GameSession::from_addr(session_obj.at()).unwrap();
    image.function(SESSION_POST_RAW.rva(), fake_session_post_raw as *const ());

    let cmd_live = build_fake_cmd(&cmd_vtable);
    FAKE_POST_MODE.with(|mode| mode.set(FakePostMode::Push { incoming_cmd: 0x7001 }));
    let CommandSubmission::Posted(t_exec_cleared) = post_session_command(m, session, NativeCommand { m, raw: cmd_live.at() }).unwrap() else {
        panic!("expected Posted");
    };
    on_transfer_cloned(handler.at(), 0x7001, 0x8001);
    retire_destroyed_incoming();

    // Link `0x8001` into `handler + 0xc8` and simulate `0x1580cd0` clearing it:
    let exec_node = TestObject::new(0x20).u64(EXEC_NODE_ITEM, 0x8001).u64(EXEC_NODE_NEXT, 0);
    let handler_with_list = TestObject::new(0x130).u64(HANDLER_EXEC_HEAD, exec_node.at() as u64);
    let mut clear_frame = HookFrame::new(&[handler_with_list.at()]);
    let mut clear_call = Call::new(&mut clear_frame, *m);
    before_clear_exec_list(&mut clear_call);
    after_clear_exec_list(&mut clear_call);
    assert_eq!(take_ticket_outcome(t_exec_cleared), Some(CommandReceipt { ticket: t_exec_cleared, outcome: CommandOutcome::Revoked, postponements: 0 }));
}

#[test]
fn purge_local_session_commands_drains_local_queues_and_stops_only_on_return() {
    use eu4_harmony_core_base::called_by_game;
    static CALLS: Mutex<Vec<(&'static str, usize, usize)>> = Mutex::new(Vec::new());

    #[called_by_game]
    unsafe extern "C" fn fake_transfer(handler: usize, flag: usize) -> usize {
        CALLS.lock().unwrap().push(("transfer", handler, flag));
        0
    }
    #[called_by_game]
    unsafe extern "C" fn fake_clear_exec(handler: usize) -> usize {
        CALLS.lock().unwrap().push(("clear_exec", handler, 0));
        0
    }
    #[called_by_game]
    unsafe extern "C" fn fake_stop(handler: usize, reason: usize) -> usize {
        CALLS.lock().unwrap().push(("stop", handler, reason));
        0
    }
    #[called_by_game]
    unsafe extern "C" fn fake_clear_batch(vec_at: usize) -> usize {
        CALLS.lock().unwrap().push(("clear_batch", vec_at, 0));
        0
    }

    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let image = Image::new();
    image
        .function(LOCAL_TRANSFER.rva(), fake_transfer as *const ())
        .function(LOCAL_CLEAR_EXEC_LIST.rva(), fake_clear_exec as *const ())
        .function(LOCAL_STOP.rva(), fake_stop as *const ())
        .function(CLEAR_COMMAND_VECTOR.rva(), fake_clear_batch as *const ());
    let m = image.memory();

    let handler = TestObject::new(0x20).u64(0, m.at(LOCAL_HANDLER_VTABLE) as u64);
    let session = TestObject::new(SESSION_BATCH_BEGIN + 0x20).u64(SESSION_HANDLER, handler.at() as u64);
    let app_obj = TestObject::new(Application::SESSION + 8).u64(Application::SESSION, session.at() as u64);
    let app = Application::from_addr(app_obj.at()).unwrap();

    CALLS.lock().unwrap().clear();
    purge_local_session_commands(m, app, false).unwrap();
    assert_eq!(
        *CALLS.lock().unwrap(),
        vec![("transfer", handler.at(), 0), ("clear_exec", handler.at(), 0), ("clear_batch", session.at() + SESSION_BATCH_BEGIN, 0)]
    );

    CALLS.lock().unwrap().clear();
    purge_local_session_commands(m, app, true).unwrap();
    assert_eq!(
        *CALLS.lock().unwrap(),
        vec![
            ("transfer", handler.at(), 0),
            ("clear_exec", handler.at(), 0),
            ("stop", handler.at(), LOCAL_HANDLER_STOP_REASON),
            ("clear_batch", session.at() + SESSION_BATCH_BEGIN, 0),
        ]
    );
}
