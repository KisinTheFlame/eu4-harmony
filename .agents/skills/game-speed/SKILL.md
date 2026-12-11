---
name: game-speed
description: Investigate slow paths and design exact speed-ups for eu4.exe and Harmony: measure bottlenecks, classify levers, prove read/write equivalence, and verify A/B gains. Use when profiling a slow game flow, evaluating speed-up candidates, or implementing a new speed-up in core/speed/src/.
---

# Investigating slow paths and building speed-ups

Every speed-up in Harmony preserves the game's exact answers ([ADR speed-ups-preserve-game-answers](../../../docs/adr/2026-11-28-speed-ups-preserve-game-answers.md)). Measure first, understand the native code to its end, pick the highest-leverage lever whose equivalence you can prove from reads and writes, and verify both correctness and wall-time gain under matched conditions.

## Steps

1. **Measure uninstrumented first.**
   - Run an isolated test game via [game-test](../game-test/SKILL.md) and sample the target flow with `cargo xtask profile --test-game <owner>` (200 Hz, no `dev.toml` hooks).
   - Cover the inputs that actually hurt: cold vs. warm caches, large scale (many saves, late-game year, heavy mods), and repeated transitions (such as switching from one loaded save to another).
   - Inspect both `eu4.exe` and `eu4_harmony_core.dll` stacks. Resolve `eu4_harmony_core.dll` RVAs against the local PDB before assuming the cost belongs to vanilla.
   - Done when every major hotspot accounting for the target wall time is identified by RVA or symbol and attributed to a concrete phase.

2. **Time boundaries precisely (`call-trace`) when needed.**
   - Use `dev.toml` `call-trace` ([dev-tools.md](../../../docs/dev-tools.md)) only after sampling locates the candidate outer and inner functions, so hook overhead does not distort what you look for.
   - Omit RVAs already hooked by Harmony (they collide at startup), and specify explicit `:N` argument counts whenever `disasm args` under-reports a function's parameters.
   - Remove temporary `dev.toml` files and stop the test game when collection finishes.
   - Done when each phase has exact call counts and durations matching the sampled proportions.

3. **Read the native code to its end.**
   - Follow [game-analysis](../game-analysis/SKILL.md) (`what`, `decompile`, `disasm`) to read every candidate function through its return and relevant callees.
   - Map its exact read set, write set, shared globals, locks, and OS or GPU calls, plus all callers and call frequency.
   - Record newly established game logic in the relevant `docs/game/` topic and refresh `docs/game/addresses.toml` with `cargo xtask addresses`.
   - Done when you can state why the game does the work, what consumes its output, and which state it mutates.

4. **Choose the highest-leverage lever.**
   - Walk the six levers below **from top to bottom**: prefer eliminating work or cutting boundary crossings before lowering complexity, tuning CPU constants, or parallelizing.
   - Reject any candidate that relies on speculative reads over mutable state, reordering dependent agents, or approximating simulation/AI answers.
   - Done when each selected speed-up names its lever, its exact dependency points, and its equivalence argument from reads and writes.

5. **Implement, check equivalence, and A/B measure.**
   - Implement the speed-up in `core/speed/src/` and register it in `core/speed/src/lib.rs` (`ALL`, which `core/app/src/speed_registry.rs` composes automatically) with a toggleable name so a developer build can switch back to the game's own path via `game-paths`.
   - Where the computation produces comparable answers, add a `checked` mode and verify zero differences with `cargo xtask scenario checked`. For speed-ups outside simulation answers (startup caching, save I/O, presentation concurrency), verify with end-to-end state checks and native read/write analysis.
   - Run matched A/B measurements (`game-paths` on vs. off, same save/cache warmth/load, no temporary probes) and confirm the real wall-time win. Run `cargo xtask offline-check` and the standard build, test, and clippy suite.
   - Done when `checked` passes with zero differences, offline checks pass, and matched A/B runs confirm the gain.

## The six speed-up levers

Evaluate candidates in this order. Earlier levers usually deliver larger speed-ups with simpler proofs and lower risk.

1. **Eliminate unnecessary work.** Work you skip beats work you speed up.
   - *Dead or overwritten work*: skip computations whose results are immediately discarded or overwritten before any reader observes them, or diagnostic work (such as stack walks) on expected paths.
   - *Cross-call and cross-reset reuse*: cache verified results across calls or world resets keyed on the real inputs (path, size, mtime, content hash), and ensure cold builds populate the same cache as warm hits.
   - *Deferral and batching*: replace per-item cache rebuilds inside a load or update loop with one pass after the batch finishes, when nothing inside the loop reads the intermediate cache.

2. **Cut expensive boundary crossings.** Crossing into the OS kernel, disk, or graphics driver costs `100x–10,000x` more than user-space instructions, even when the code is `O(1)`.
   - Replace unbuffered file-stream seeks/reads with buffered or in-memory reads.
   - Replace cross-process memory APIs (`WriteProcessMemory`) on hot paths with guarded in-process writes.
   - Reuse OS metadata returned during enumeration (such as `FindFirstFileW` timestamps) instead of issuing per-file `stat` calls.
   - Batch GPU resource uploads instead of locking textures per item.

3. **Lower asymptotic time complexity.** Fix scaling traps that explode with save count, campaign year, or mod size.
   - Replace `O(N^2)` sorted-vector insertions or linear bucket scans with append-and-sort (`O(N log N)`) or direct indexing (`O(1)`).
   - Pre-fetch expensive sort keys once per element (Schwartzian transform, `O(N)`) instead of recomputing them inside a comparator (`O(N log N)`).

4. **Lower pure-CPU constant factors.** Once the work, boundaries, and complexity are right, trim per-step CPU cost.
   - Remove redundant large struct copies, CRT string formatting/parsing (`sscanf`), and per-item heap allocations on hot loops.
   - Exploit algebraic structure such as symmetry (compute only the upper triangle of a symmetric matrix and mirror writes).

5. **Parallelize serial work (shorten the critical path).** Use worker threads when the remaining work is essential and its reads and writes are provably independent across all callees.
   - *Homogeneous data parallelism*: partition independent entities (countries, provinces, matrix rows) across the worker pool.
   - *Heterogeneous task parallelism*: overlap distinct, dependency-free phases within the same flow (for example, clearing the previous world while inflating and checksumming the next save, or writing non-loop save sections on the main thread while workers serialize countries and provinces).

6. **Decouple concurrency and trim lock contention.** For multi-threaded paths where wall time is spent waiting rather than computing.
   - *Reduce lock contention*: narrow critical sections and lock-order retention scopes (such as the presentation lock) while preserving every genuine crossing invariant.
   - *Offload off the critical path*: move work whose output is not consumed immediately (such as save compression or background writes) onto a background thread to hide latency rather than cut total CPU.

## Pitfalls to check explicitly

- **Framework self-inflicted cost**: Always check Harmony's own hooks, repairs, and caches in the profile. A repair running a syscall per entity or a cache that fails to populate on its first cold build can erase larger wins.
- **Hidden second-transition paths**: Always measure both the first transition from a fresh state and a repeated transition (such as clicking a second save after a save is already loaded), where world-reset paths often dominate.
- **Observer vs. detour overhead**: Adding a per-element detour that still calls back into a hot game loop can leave `O(N^2)` work intact; check whether lifting the hook one level higher enables batching or symmetry.
