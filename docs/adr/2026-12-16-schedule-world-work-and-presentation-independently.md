# Schedule world work and presentation independently

**Partly superseded.** [ADR publish-game-data-for-interface-reads](2026-12-18-publish-game-data-for-interface-reads.md) supersedes both the L2 checkpoint loans and the proposed third thread for interface calculations. The simulation thread captures each immutable `Publication`. The OS main thread updates the interface and submits ordered inputs. Under [ADR record-device-commands-for-the-drawing-thread](2026-12-16-record-device-commands-for-the-drawing-thread.md), the drawing thread executes recorded Direct3D 9 commands, including `Present`.

This decision superseded the turn protocol of [ADR simulation-runs-off-the-main-thread](2026-12-01-simulation-runs-off-the-main-thread.md). The sections below describe the original division of work.

The [rendering audit](../research/native-render-ownership/README.md) found native draw calls that follow pointers back into that world. A second copy of a pointer list still depends on the lifetimes of its targets. Publishing the map, flags and window placements separately also let a handler repaint one part of a frame after another part had already become visible.

## Who can run

| Owner | Work | Boundary |
| --- | --- | --- |
| [Simulation thread](../../core/render/src/drawing/world.rs) | One local session update or one autosave | Holds the world until completion or a cooperative checkpoint. Never presents. |
| [OS main thread](../../core/render/src/drawing/schedule.rs) | Messages, input, native controls, frame capture, map camera, drawing and device changes | Needs the world for a native interface pass. Can present a sealed frame without taking it back. |
| [Interface thread](../game/interface/frame-lifecycle.md#page-values-during-a-native-refresh) | Ordered [government culture lists](../game/interface/government-cultures.md) and [diplomatic opinion](../game/interface/diplomatic-opinions.md) search, filtering, column formatting and grouping by sort key | Works on copied values alone. It can run while either of the other threads works. |

Each page keeps one replaceable input and its answer. The interface thread can start an opinion search on the previous country data while the main thread samples the world again. The main thread accepts a ready answer only for equal input in the current generation. It chooses the live sort and direction, resolves ties in native list order and updates the controls. If no answer matches, the game computes the lists immediately. Replacing an input or draining world work detaches the old answer even if its calculation finishes later.

The scheduler can refresh the display while simulation advances. A full interface update and drawing still run in sequence on the main thread. The [game's short tasks](../../core/render/src/drawing/parallel.rs) inherit their caller's access and join it. The [save pool](../../core/speed/src/pool.rs) runs one batch at a time with the submitter's help.

## One update per native batch

The scheduler and single-slot executor replace the old coordinator, simulation jobs and `WorldGate`. A completion records the world and session. The next matching normal frame consumes it once at the [in-game session call](../game/scripts/commands.md#local-command-order-across-days), including when the player pauses. Commands produced by that batch stay queued while the normal frame handles input and may post the next tick. Draining them earlier lets their replies overtake that tick and changes game answers.

An autosave has its own request and produces no session completion. Poll extension save data on the main thread. Save before executing the queued tick, including on synchronous recovery. A save may leave commands ready for the next update before the next interface pass.

During simulation, an L1 refresh tries the presentation lock without waiting. Input that needs the world requests an L2 pass. At a checkpoint the worker releases any presentation ticket and offers the world. The main thread may run one native interface pass, restore the daily and random flags, then return that particular loan before drawing. New input during the pass can request another. If the worker finishes first, the normal pass handles the native event list. A missing frame alone can request one retry per command batch.

Completion and loan offers wake the message-aware display wait. The executor checks ownership under its lock, so observing a wake cannot consume either. A missed display takes a deadline even at unlimited frame rate. A full or inline frame without a successful Present waits interruptibly outside the presentation lock.

## One publication per prepared frame

At the native draw site, [staged](../../core/render/src/drawing/staged.rs) keeps a private draft. Finish full-frame handlers and input, refresh any affected map values, then [publish together](../../core/render/src/drawing/staged/publication.rs). Every reader holds one main-thread frame with the idler, sequence, scene, map, flags and placements. A command-only pass can retire it. It cannot patch it. Reuse storage only after readers release it.

On the first draw of each published sequence, the main thread [builds the border records](../../core/render/src/drawing/borders.rs) from the captured segment values and palette. All wrap views and L1 redraws reuse the same six color pointers per colored segment. A dedicated worker could start earlier, but a repaint could discard that work and a late result would force the draw to wait or repeat it.

The frame owns its values. Native meshes, animation, GPU resources and live windows still require guarded lifetimes. Keep the presentation lock through Present, [crossings](../../core/render/src/drawing/crossings.rs) for shared access, and [deferred calls](../../core/render/src/drawing/deferred.rs) for ordered main-thread work and destruction. Remove a guard only when its producers, every reader and retirement all have independent ownership. A surviving frame reference cannot authorize drawing after revocation.

## Recovery and verification

Pause, unsupported sessions and failed preparation can run inline under exclusive access. Resume at the first unconsumed native step. If sealing fails after that opportunity, retire the draft and retry inline next time. Recursive callbacks cannot start a second turn.

Before a [device reset](../game/interface/rendering-architecture.md#device-check-and-reset), restore borrowed flags and release the presentation ticket before draining world work. Revoke frame resources, preserve the same world's completion and finish any outstanding save once. An in-game load or idler switch also drops the completion and drains deferred calls. Shutdown discards pending UI calls, releases meshes and joins the interface and simulation threads.

Compare ordered commands against the native path in `simulation-order`. Exercise input, pause, saves and reloads with `campaign` and `concurrency`. Check camera motion, all map views and device recovery separately. [ADR speed-ups-preserve-game-answers](2026-11-28-speed-ups-preserve-game-answers.md) applies even when skipping presentation.
