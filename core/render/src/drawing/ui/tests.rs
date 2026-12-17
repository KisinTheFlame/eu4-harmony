#[test]
fn row_modules_do_not_import_native_access() {
    use eu4_harmony_core_native::points::blank_non_code_after_cfg_test;

    for (page, source) in
        [("culture", include_str!("culture/rows.rs")), ("opinions", include_str!("opinions/rows.rs")), ("ledger", include_str!("ledger/rows.rs"))]
    {
        let code = blank_non_code_after_cfg_test(source);
        let compact: String = code.split_whitespace().collect();
        for dependency in ["eu4_harmony_core_native", "hooked_memory", "unsafe", "*mut", "*const", "data::", "native::", "capture::", "Refresh"] {
            assert!(!compact.contains(dependency), "{page} rows depend on {dependency}");
        }
    }
}
