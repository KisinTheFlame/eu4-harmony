# Systematic release QA (`cargo xtask scenario release`)

## Goal

Upgrade the single `release` scenario set so it systematically detects regressions in game correctness, state hygiene, save fidelity, visual/input liveness, concurrent off-main-thread simulation, player-facing features, Framework UI, native repairs, fault handling, and CLI integration—with deterministic Given-When-Then assertions and anti-drift coverage guards.

## Accepted constraints

- **Single authoritative gate**: Keep `release` as the sole pre-release gate (up to 4 concurrent test games). Prefer thoroughness and deterministic assertions over a rigid 30-minute cap.
- **Unattended and non-intrusive**: Every `release` scenario runs hidden and unattended without stealing desktop focus. The few desktop/human-perception checks stay in the short manual checklist in [releases.md](../releases.md#manual-pre-release-checklist).
- **Pure player build, minimal dev probes**: Never compile test-only code into player builds and do not bloat the public `remote` API for test-only queries. Add only minimal `#[cfg(feature = "dev")]` read-only probes/switches (`framework_ui` layout/state, `fixed-rng-seed`) plus structured log events.
- **Zero-tolerance health baseline**: Fail any scenario on framework `Error`/`Critical` log records (`core`, `core-emergency`, `proxy`), unexpected game `logs/error.log` additions from framework/extension/font/asset paths, unexpected new crash folders, or memory regressions, with explicit audited allowlists only for genuinely harmless noise. Never allowlist real bugs.
- **Controlled RNG without vanilla `-seed`**: Do not pass vanilla `-seed` (which forces EU4's AI stage back to single-threaded execution). Use a `dev`-only `[test-switches] fixed-rng-seed` switch that seeds EU4's global and world RNGs without setting `[0x23581c0]`, keeping multi-threaded AI active.
- **Player-centric equivalence chain**: Verify `Vanilla paused start/load == Harmony cold start/load == Harmony post-return warm start/load == Harmony multi-format save-load round-trip` via a shared two-tier `WorldSnapshot` (`deterministic` core + `rng_dependent` opening layer), alongside a real first-year campaign loop, long-run AI world liveness, and pixel-diff visual liveness.

## Topology (20 scenarios in `release`)

Retained and strengthened (10):
1. `sweep` (player): full capability and edge-argument catalogue sweep.
2. `sessions` (player): session transitions, compressed & uncompressed autosaves, cold-vs-post-1800-return `WorldSnapshot` hygiene diff, multi-format (compressed, uncompressed, non-ASCII, ironman) save-load round-trip fidelity, `return_without_restart = no` PID change, `save_ironman_before_load = yes/no`, failed ironman load rollback safety (missing & corrupt saves), visual liveness, tightened memory bounds.
3. `achievements` (player): non-ironman/changed-checksum eligibility plus in-game load `save_checksum` verification.
4. `extensions` (player): extension sandbox, errors, limits, reload, ironman save data.
5. `windows` (player): native extension windows, ordering, camera-pan map-icon Z-order non-bleed check, army panel, picker hit-blocking, and speed-5 scrollbar hover.
6. `repairs` (player): UTF-8 mercenary color strip, reformation center detach, `supporters` subject teardown, and `timeline` history playback.
7. `font-growth` (dev): main-menu/lobby (`grow-pages-on-menu`) and in-game (`grow-pages`) Unicode font page growth and map-name rebuilds.
8. `crash-dumps` (dev): controlled SEH crash (raw + direct slimmed + About-UI exported ZIP slimmed minidump `dbgeng` stack verification), Rust `panic = true` (exit code 3 + `core-emergency.log`), `fail-startup = true` (`report.txt`), non-fatal recovery (missing font, bad manifest, `test-notice`), and live `version.dll` proxy corrupt-core failure path.
9. `long-1800` (player): 1800 to 1821.1.3 end-date boundary, AI world liveness checks (start/mid/end), periodic visual liveness, tightened memory bound.
10. `checked` (dev): all 19 reachable checkable speed-ups (including `music` via second launch; vanilla skips `dlc-verify` on direct non-launcher launches because `[dlc_manager+0xe0] = 1`), synthetic complex mod (non-ASCII paths, localisation overrides, equivalent triggers, custom GFX), cold `shadercache` nested-dir invalidation, and `fixed-rng-seed` 1444/1800 all-speed-ups-ON vs `game-paths = ["all"]` OFF full-snapshot equivalence plus in-process return full-snapshot check.

Focused scenarios (10):
11. `campaign` (player): 1444.11.11 initial data sanity, first-year player campaign loop (economy, advisors, diplomacy, buildings, recruiting, monthly tick, war, movement/battle/siege, peace/territory change), capability semantic loops and `signals`, extension `map.paint` restoration, and war/view/event first-frame visual liveness.
12. `extension-actions` (player): live multi-extension orders, follower propagation, `OwnGuard` silence, peer handoff, and player override signals.
13. `features` (player): mouse-wheel zoom matrix (including lobby and cursor/screen anchors), `frame_rate_limit`, stationary map-mode/ownership deferred map-color refresh + map-mode preservation across in-game loads, custom speeds 1–5 across the 10 days/s threshold, music mixing/loudness/leveling path, and core-icon highlight.
14. `text` (player): English default original bitmap fonts, CJK (`simp_chinese`, `japanese`, `korean`) bundled default fonts, custom system font + per-role sizes (`body_size`/`heading_size`/`console_size`/`map_size`) + `map_outline`, and UTF-8 edit-box character navigation/deletion/special continuation bytes/horizontal scroll/ellipsizing.
15. `mod-compat` (player): synthetic legacy CJK mod (`qa-cjk-legacy`: 52 three-byte escapes, `¿` surnames, Spanish `¿Seguro?`, DXT3 `Mapfont.dds` without degrading `map_outline`, Windows-1252 `.gui`), modern UTF-8 CJK mod (`qa-cjk-utf8`: UTF-8 BOM scripts, BOM-less UTF-8 YAML, UTF-8 token normalization, culture-based East Asian & Manchu naming, zero `error.log` explosion), extreme community-script stress mod (`qa-extreme-scripts`: 12k comment-only file, 30k mixed-comment UTF-8-BOM file + live decision with 16-deep nested and 80-branch wide triggers, 100 `common/event_modifiers` entries, 100 `remove_country_modifier` calls, near-512-byte quoted UTF-8/Win-1252 token readback, `localisation/replace/` legacy overrides over BOM-less YAML, non-ASCII descriptor), and corrupt `dlc_load.json` startup recovery.
16. `concurrency` (player): deterministic high-frequency interaction script during late-game speed-5 off-main-thread simulation (pan, zoom, hover, panels, pause/resume) with responsiveness and visual liveness assertions, plus immediate load/return during active speed-5 and compressed/uncompressed background saving.
17. `drawing-crossings` (dev): two-phase concurrent rendering crossing audit (`qa-drawing-crossings`: canals, monuments, buildings, CoT, reform centers, capital move, ceding, devastation, war, rebels, visible event windows) combining unheld renderer-fallback + simulated `Present` overlay probing (`simulate-present-overlay = true`) with single-threaded `[crossings] enabled = true` `.pdata` stack auditing.
18. `framework-ui` (dev): read-only `dev` layout/state probe + real `input` driving main-menu and in-game pause-menu corner bar, Mods window, all 8 Settings pages, immediate vs restart settings persistence, live language hot-switch, dirty-state troubleshooting ZIP export with bidirectional redaction/preservation/allowlist validation, modal auto-close on session start, at `game_ui_scale = 1.0`, `1.5`, and compact windowed `1280x720 @ 1.0`.
19. `quarantine` (dev): `[heap-census] enabled = true` + `memory.quarantine` across session transitions, `supporters`, reformation centers, and window teardown asserting zero UAF writes.
20. `cli` (player): compiled `eu4-harmony.exe` against a live test game (`game` commands, `reload`) plus `check`, `test`, `wiki`, and byte-exact `backup`/`restore`.

## Execution slices & completion conditions

1. **Slice 1 (Infrastructure)**: Runner global health audit (`Error`/`Critical` logs, `error.log`, unexpected crash folders), shared `WorldSnapshot` (`snapshot.rs`), visual liveness helper (`visual.rs`), and `cargo test` coverage registry guards (settings, checkable speed-ups, repairs, capability groups).
2. **Slice 2 (Correctness & Equivalence)**: `dev` `[test-switches] fixed-rng-seed`, `sessions` upgrades, `campaign`, `long-1800` world liveness, synthetic complex mod, and `checked` 20/20 + vanilla snapshot equivalence.
3. **Slice 3 (Features, Concurrency & Repairs)**: `features`, `text`, `concurrency`, `quarantine`, and `repairs`/`windows`/`achievements` upgrades.
4. **Slice 4 (Framework UI, Faults & CLI)**: `dev` Framework UI read-only probe, `framework-ui`, `crash-dumps` fault/degradation expansion, and `cli`.
5. **Slice 5 (Calibration & Verification)**: Run full `cargo xtask scenario release`, investigate and fix any real bugs uncovered, calibrate allowlists and memory thresholds from measured data, update [dev-tools.md](../dev-tools.md), and pass `cargo fmt --all`, `cargo build --release`, `cargo test -q` (default + `dev`), all three `cargo clippy` checks, and `cargo xtask offline-check`.
