---
name: game-analysis
description: Analyze eu4.exe and game DLLs: look up known addresses (what), decompile functions to read logic (decompile), and search callers, strings, vtables, or exact bytes (disasm). Use before reading game code, finding dependency points, or calling external decompilers on eu4.exe.
---

# Analyzing the game binary

Use the repository's own tools (`what`, `decompile`, `disasm`) to study `eu4.exe` and the DLLs in the game folder. They keep all addresses in RVAs, share `docs/game/addresses.toml`, and cache Ghidra's analysis locally instead of repeating cold imports.

Do **not** open `eu4.exe` through REA's ephemeral Ghidra session: REA runs a fresh `-import -deleteProject` with full auto-analysis each session and hits its 330-second startup timeout. Use `cargo xtask decompile` instead.

## Tool split

- **Default to `decompile` for reading function logic** (control flow, field reads/writes, callee interactions, and state ownership).
- **Use `disasm` for binary search and exact instruction ground truth**: strings, callers/callees, vtables, data dumps, dependency-point bytes, observer argument counts, short leaf/thunk functions, and verifying exact instructions when pseudocode looks ambiguous.

## Workflow

1. **Check prior knowledge first (`what`)**:
   - By RVA: `cargo xtask what 0x8fa80` — shows the index entry (and containing function), matching paragraphs from `docs/game/`, and references in `analysis/src`, `core/src`, and `xtask/src`.
   - By keywords: `cargo xtask what color fill` or `cargo xtask what advisor` — case-insensitive AND search over `name` and `notes` in `docs/game/addresses.toml`. Single hits expand automatically.
2. **Locate addresses, callers, vtables, and strings (`disasm`)**:
   - Use pure-Rust lookup (`--module <file>` switches from `eu4.exe` to another game DLL such as `pops_api.dll`; non-`eu4.exe` modules do not apply `eu4.exe` names):
     - `str:TEXT` / `stri:TEXT` / `wstr:TEXT`: ASCII, case-insensitive ASCII, and UTF-16LE string searches with code references.
     - `callers:RVA[:N]` / `callees:RVA[:depth]`: direct callers/vtables and outgoing call trees (default depth 1, max 5).
     - `vtable:RVA[:N]` / `slots:VTABLE:OFF...`: inspect vtable slots (auto-stops at non-code pointers or the next code-referenced table, capped at 128).
     - `data:RVA[:N]`: hex/ASCII dump with relocated image pointers and string previews.
     - `refs:VALUE[:N]`, `chain:GLOBAL:OFFSET[:N]`: instruction scans for globals, vtables, and pointer chains.
   - Once you have a target function RVA, switch to `decompile` to read its logic.
3. **Read function logic (`decompile` — default)**:
   - Query one or more RVAs (function starts or interior addresses):
     ```powershell
     cargo xtask decompile 0x8fa80 0x8f450
     cargo xtask decompile --module pops_api.dll 0x6bd70
     ```
   - Queries run against an auto-started read-only warm Ghidra server on `127.0.0.1` (15-minute idle exit), so consecutive queries finish in under a second.
   - For `eu4.exe`, Ghidra default symbols (`FUN_14...`, `DAT_14...`, `LAB_14...`, `PTR_..._14...`) are rewritten to RVAs and `docs/game/addresses.toml` names/notes are overlaid live.
4. **Verify exact instructions and dependency-point bytes (`disasm`)**:
   - Extract bytes and confirm calling conventions or hook sites with `uses:RVA:VALUE...`, `bytes:RVA:N`, `args:RVA`, or targeted disassembly `RVA:N` (note the colon, e.g. `0x8fa80:24`).
5. **Record what you establish**:
   - Document verified behavior, RVAs, callers, state ownership, and limits in the relevant topic under `docs/game/`.
   - Run `cargo xtask addresses` to refresh `docs/game/addresses.toml`, and fill in learned `name` entries by hand.

## Setup and server management

- **First-time initialization** (only if `decompile` reports no analyzed project for that binary SHA-256, stored under `%LOCALAPPDATA%\eu4-harmony-dev\ghidra\` or `EU4_HARMONY_DEV_DIR`):
  ```powershell
  cargo xtask decompile --init
  cargo xtask decompile --init --module pops_api.dll
  ```
- **Server options**: `--oneshot` avoids leaving a warm server running, `--timeout <seconds>` overrides the 60-second per-function limit, `--status` inspects cached projects and live servers, `--stop [--module <file>]` stops warm servers, and `--rebuild` re-runs full auto-analysis.
- **Toolchain configuration** (if `decompile` reports Ghidra missing): configure `GHIDRA_INSTALL_DIR` and `JAVA_HOME` (or `PATH`), or `%LOCALAPPDATA%\eu4-harmony-dev\ghidra.toml` (outside the repository) with `ghidra_dir`, optional `java_home`, and optional `max_mem` (otherwise `GHIDRA_HEADLESS_MAXMEM`, `GHIDRA_MAXMEM`, or half of physical RAM clamped to `2G..=8G`).
