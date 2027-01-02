# Bundle Unicode line breaking instead of loading Windows `icu.dll`

The framework computes Unicode line-break opportunities (UAX #14) in pure Rust using ICU4X's `icu_segmenter` crate (`default-features = false`, `features = ["compiled_data"]`, rule-table segmenter `LineSegmenter::new_for_non_complex_scripts`) rather than dynamically loading `System32\icu.dll` at startup.

This supersedes the `icu.dll` consequence of [ADR built-in-unicode-module](2026-10-27-built-in-unicode-module.md). In practice the framework used `icu.dll` exclusively for UAX #14 line breaking (both game text wrapping and framework UI paragraph wrapping), never for graphemes or case folding in production. Because `eu4-harmony-core` already links ICU4X 2.4.0 foundation crates transitively via `idna`, adding `icu_segmenter` 2.4.0 without its `auto`/`lstm` complex-script models reuses the same ICU4X generation while keeping the binary delta small.

## Considered Options

- **Keep loading Windows `System32\icu.dll`**: zero extra binary size, but hard-blocks startup on Windows 10 builds older than 1903 (such as Windows 10 LTSC 2019 / 1809) and compatibility layers (Wine/Proton) that lack or ship an incomplete `icu.dll`, and incurs per-thread ICU iterator state and C FFI overhead.
- **Use a standalone third-party UAX #14 crate (`unicode-linebreak`)**: minimal dependency graph and small tables, but unmaintained since 2023 on an older Unicode version and separate from ICU4X.
- **Use DirectWrite `IDWriteTextAnalyzer::AnalyzeLineBreakpoints`**: ships with DirectWrite on all Windows 10 versions, but requires UTF-8 to UTF-16 conversion, COM sink boilerplate, and host-dependent behavior.

## Consequences

- Startup no longer checks for `System32\icu.dll` or displays `EU4HARMONY_STARTUP_OLD_WINDOWS`; Windows 10 builds prior to 1903 and Wine/Proton environments without `icu.dll` can load Harmony.
- Line-break computation is infallible, stateless, thread-safe, and deterministic across OS versions and locales, with no `unsafe` FFI or thread-local break-iterator handles.
- Southeast Asian complex scripts that require dictionary or LSTM word segmentation (Thai, Lao, Khmer, Burmese) are not segmented by dictionary; CJK, Latin, Cyrillic, and other UAX #14 rule-based scripts follow the compiled Unicode rules.
