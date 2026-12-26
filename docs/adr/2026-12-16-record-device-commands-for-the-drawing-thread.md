# Record device commands for the drawing thread

This supersedes the thread assignments for device submission and page calculations in [ADR schedule-world-work-and-presentation-independently](2026-12-16-schedule-world-work-and-presentation-independently.md). Its session command order and publication of a prepared frame still apply.

[ADR publish-game-data-for-interface-reads](2026-12-18-publish-game-data-for-interface-reads.md) completes the path from simulation to the interface. Immutable `Publication` values and ordered inputs replace L2 world loans.

The game walks [live GUI objects](../game/interface/gui-drawing.md#what-the-drawing-reads-and-writes-as-it-draws) and can update the world, a cached label or a mesh during drawing. Moving that walk to another thread would require keeping the presentation lock until the walk finished. Moving only Present would still leave all draw calls on the producer and allow the next frame to overwrite the same resources.

## Decision

With the drawing speed-up active on DX9, the OS main thread handles input, the camera and native traversal. It computes [culture lists](../game/interface/government-cultures.md) and [opinion selections](../game/interface/diplomatic-opinions.md) on demand. Both require a fresh sample at the point of use. Computing an answer ahead of time had to repeat the sample or risk binding stale rows. Each page can reuse its last answer for equal input.

The [drawing thread](../../core/render/src/d3d9/stream.rs) executes an ordered stream of [device commands](../game/interface/rendering-architecture.md#device-commands-in-harmony), including off-screen passes, resource updates and Present. A command owns its arguments and retains the actual interfaces of the multithreaded device. The drawing thread operates without the presentation lock. Native control addresses, game renderer state and world loans stay with their producers.

## Consequences

The prepared frame can supply several views as the camera moves. Each traversal records fresh commands. Each batch executes once, in order. A batch can depend on earlier uploads and cached device state. Dropping a sealed batch or replaying it against another device would break those dependencies. When capacity is tight the scheduler can skip generating a view while preserving pending uploads.

Acceptance lets the producer continue. The actual device result arrives later. An operation requiring an immediate answer from the device must first finish any recorded work it depends on. The window thread still handles device creation, reset and final release. Ordinary resource creation and Direct3D's internal synchronization can also block a caller.
