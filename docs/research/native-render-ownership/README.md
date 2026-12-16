# Can the native renderer draw without the live world?

**Keep the native renderer and its resources on the OS main thread. The current frame entry cannot run on snapshots alone.** The smallest useful unit to migrate includes the code that builds a visual object, all data it can still look up during a draw, and its destruction. Moving only the final draw call leaves access to objects the simulation can replace.

This is a feasibility audit of EU4 1.37.5 on DX9 and Harmony at `7080d19d`, which used [the two-thread design](../../adr/2026-12-01-simulation-runs-off-the-main-thread.md). It proposes boundaries for single-player campaigns. See [ADR schedule-world-work-and-presentation-independently](../../adr/2026-12-16-schedule-world-work-and-presentation-independently.md) for the subsequent implementation and its limits.

## Where ownership has to change

| Area | Candidate for reuse | Dependency that still crosses the proposed boundary |
| --- | --- | --- |
| [Map](map.md) | Native geometry, camera calculations, wrapped views and border submission | The map and world share province storage. A border segment can retain six color pointers. The classifier also rereads ownership and mode. A copy of the segment bytes is insufficient. |
| [Entities](entities.md) | Native models, poses, effects and view submission | The province marker selects representative units. A movement arrow reaches back into its unit's place during drawing. Entity updates also emit events, change lifetimes and advance random state. |
| [GUI](gui.md) | Native types loaded from the effective mod files, layout, clipping, fonts and hit testing | A text run containing `@TAG` can query countries at draw time. Masked shields write shared sprite state. The input lists borrow the same nodes the frame walk updates. |
| [Device and frame](../../game/interface/rendering-architecture.md) | The original renderer, shaders, device, window and presentation order | One frame can contain several scenes. Other paths can present independently. Invalidations walk object and listener lists even on a path without a device reset. |
| [Load and exit](../../game/program/loading.md) | Existing loading and front-end paths while campaign workers are quiescent | Loading can create resources and present. [Normal exit](../../game/program/startup.md) may skip the graphics destructor. A worker lifetime tied only to that destructor would be unsafe. |

### Three responsibilities

1. **Simulation** owns campaign mutations and the native queries that still require them. Export values at a consistent safe point. Keep original command validation and execution here, including side effects formerly performed by dialog handlers. The [alliance dialog](../../game/diplomacy/diplomacy.md#sending-one-as-the-player), for example, writes the last offer before posting.
2. **Interface logic** consumes immutable data and owns logical selection, navigation and pending actions. It can return values such as a list's rows, styles, descriptions and enabled states. It cannot call arbitrary native control methods. A query that has not yet been separated must remain on the existing synchronized path. A cached answer for another target or world version is invalid.
3. **Presentation on the OS main thread** owns the camera, scene, native controls, layout, hit testing, renderer and device. Send stable action and object identifiers with the displayed generation back to interface logic. Keep the hit result paired with the frame the player saw. Native pointers stay local, including pointers from a shared sprite type to its active state. Native worker jobs must join before the owner reuses or retires their inputs.

An interface worker is useful only for logic that can run entirely on values. The evidence argues against moving a live window tree to that worker. It does not establish that a third thread improves performance.

### Lifetime rules to test

- Give each campaign a generation. Publish mutually dependent data together, including mode, map colors, borders and legend. Every publication is complete. Reuse unchanged immutable values and bound the number of retained versions.
- Preserve ordered events such as a dialog opening and closing or a one-shot effect separately from replaceable state. Retire an old object only after the final submitted view, hit list and queued event referencing it have finished. A delayed command needs a fresh validity check against the current world.
- Device invalidation and world replacement are independent. On reset, retain CPU inputs and discard old device handles. Rebuild only after native restoration succeeds. On load, stop publication, drain users of the old scene, clear pending work for that campaign and let the native loader own the transition. Reenter after a complete first publication. Cover restart and shutdown explicitly.

## Evidence from this checkout

### Static coverage

Used the repository's `what`, `disasm` and `decompile` tools on the local executable (SHA-256 prefix `9ad3efe1af169f40`). The [device and frame account](../../game/interface/rendering-architecture.md#device-check-and-reset) records the verified branches. The subsystem notes separate new findings from prior analysis.

Scanning every eight-byte slot from `0x1fd10f8` through `0x1fd1378` with `disasm refs:<slot>:5000` found **1,150 instructions in 276 exception-directory ranges** across all 81 slots. The disassembly showed 889 calls through slots, 251 moves and 10 jumps. There were 12 references each to BeginScene and EndScene, 23 to setting the render target and seven to Present. A slot load is not necessarily an executed call. An unwind range can be a fragment of a function.

Intersecting those range starts with the starts returned by `refs:<global>:ffff` gave 19 for the world (`0x233fe78`), 5 for the country manager (`0x233d8d0`) and 23 for the map database (`0x233fed8`), **35 distinct ranges** after overlap. These are review candidates, not a count of required hooks. For example, map dimensions and live provinces may both be reached through the map. Conversely a caller can pass in a live pointer without the callee ever referencing a global. The search misses leaf code outside the exception directory, indirect chains and aliases. The backend selector `0x16c1480` itself illustrates the leaf omission.

### What the guards protected at the audited revision

Comparing `disasm data:0x1fd10f8:288` with `RENDERER_TABLE` in [crossings.rs](../../../core/render/src/drawing/crossings.rs) matched all 73 nonzero entries to the initial DX9 targets. The eight omitted targets return constants, return immediately or compute the embedded context address. This verifies the table contents on disk, without establishing the caller's ownership of the context or the lifetime of the resource behind a handle.

The [crossing table](../../../core/render/src/drawing/crossings.rs) contributed 13 entry points and six additional place, unit, animation and particle guards to the scenario. The [deferred table](../../../core/render/src/drawing/deferred.rs) contributed 13 more and a range inside the save path. [Cursor handling](../../../core/repairs/src/cursor.rs) contributed two. Those declarations describe the original scan. The [current scenario](../../../xtask/src/scenario/drawing_crossings.rs) checks the canal layer dispatch range and both empty and populated rebuilds. The leaf allowlist, renderer fallback and lock tracking remain separate.

The current queue can hold native addresses of an idler, province, interface, model entry, event or message handler until the next coordinated replay. It relies on the existing world and presentation boundary. Extending its lifetime across arbitrary world advances would require replacing those borrows. At the audited revision, keeping only temporary highlights still left live inputs in the classifier. The [border implementation](../../../core/render/src/drawing/borders.rs) now consumes owned values for prepared draws. Retain the existing guards for every unmigrated path.

### Observed world-to-graphics paths

On 2026-12-15, ran the existing [drawing-crossings scenario](../../../xtask/src/scenario/drawing_crossings.rs) on a developer build, hidden in an isolated test game. Both phases used France in 1444 and the scripted `qa-drawing-crossings` mod for 18 days each.

- **Concurrent phase.** The canal guard recorded 24 entries. There were zero unheld renderer fallbacks, unheld mesh releases or overlay-probe failures. A guarded crossing can still block drawing. The run exercised the locks at the audited revision.
- **Scanning phase.** The developer build kept simulation on the main thread for the process-wide page scan. It observed an autosave and message dispatch. Of 479 distinct stack records, 420 belonged to the world thread and 59 were background records. All 420 matched an existing guard, guarded range or approved leaf. The scanner sees execution on watched pages, not every call or data access.

Of the 420 world stacks, 159 had a first frame in `d3d9.dll` or `d3dx9_43.dll`. Each contained exactly one of the following return addresses. Counts refer to distinct stack records in this sample, with no weighting by frequency or time.

| Return RVA | Path confirmed by the caller | Records | What has to move together |
| --- | --- | ---: | --- |
| `0x8c089e` | Message dispatch after its popup call | 89 | Window creation, button textures and text composition. Event order and pause behavior must survive a delayed display. |
| `0x10b7e76` | Minimap texture update during daily refresh | 41 | World-dependent pixel generation, a complete pixel version and main-thread upload. |
| `0x78f22b` | Canal layer rebuild | 29 | Geometry, visibility and the lifetime of both vertex and index buffers. |

These three paths do not bound other saves or mods. The test did not exercise a snapshot renderer, device loss, every map mode, long camera movement or every indirect control callback. The scan cannot detect a GPU-independent read of a live field in a previously entered page.

## First migration and rejection criteria

Start with the [border pass](map.md) in shadow mode. It covers real ownership changes, selection, hover, timeline and camera wrapping while keeping the original shaders and geometry. Compute both sets of outputs at the same stable point. Compare every ordered list entry, endpoint, resolved color and view mask before letting the new data drive native drawing. Do not execute the entire frame twice. It advances clocks, triggers events and writes input state.

Then isolate the movement arrow and paired inline and masked flags. Compare a fixed camera and scripted motion, with the same effective assets, settings, viewport, animation clocks, random states and resource readiness. Compare native intermediate values before comparing captured pixels. Include hit targets and clipping at fractional GUI scale. Cover unload during pending updates, device loss and replay after reset. Reject a path if any world pointer survives publication, a native callback still needs the live world, a visual event fires twice, or a newly exposed view needs a new simulation tick to render existing state.

The remaining high-risk questions are who consumes each projected selection and animation event, how to separate map-name queries from resource creation, and how far native window constructors and callbacks can run with only prepared values. Until those are settled for a subsystem, its existing synchronization stays in place.
