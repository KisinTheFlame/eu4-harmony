# Unit models, animation and particles without live world pointers

**Keep the native scene and its lifetime on the OS main thread.** The simulation can publish the choice of unit to show and the values needed to place it. A model per unit would give the wrong picture for a stack. A copy of the native submission lists would still let drawing follow live pointers.

## Evidence and scope

The initial static survey used `xtask what`, `decompile` and `disasm` on the local 1.37.5 executable (SHA-256 prefix `9ad3efe1af169f40`), against checkout `7080d19d`. The [mesh submission study](../../game/interface/scene-mesh-submission.md) follows the normal and shadow passes through to their final resource reads.

- Earlier work identified [the scene lists](../../game/interface/map-drawing-reads.md), the [skeletal and particle clocks](../../game/interface/frame-lifecycle.md#3d-skeletal-animations-and-particles-in-capplicationupdate-read-2026-12-13) and the [world and interface pointer census](../../game/program/world-interface-coupling.md). The current [animation stepping](../../../core/render/src/drawing/animations.rs) runs selected workers under the presentation lock and preserves the entity update's interval. The [crossing guards](../../../core/render/src/drawing/crossings.rs) coordinate lifetime changes. Their presence explains why worker reuse in the current design says little about independent ownership.
- This pass followed the [province marker and selection mesh](../../game/interface/frame-lifecycle.md#unit-models-selection-and-movement-arrows) and the [movement arrow](../../game/interface/movement-arrows.md) from creation to use and release. The field at `place + 0x70` holds an arrow. The decisive evidence is the store of a back-pointer at `0x1448764` and its use through an indirect call at `0x15aacd3`.
- The [entity manager and event paths](../../game/interface/frame-lifecycle.md#entity-update-submission-and-lifetime) were checked separately, including manager setup and teardown, view iteration, the event interval, child effects, random state and the contents of a queued event. The reader of the queue is still unknown. `disasm chain:0x2349518:0x40` and `disasm chain:0x2349518:0x48` found no access to either field through the same register in the six instructions following a global load. A manager passed as an argument or reached through a service table escapes that test.

### Bounded search for dependencies

For each root, take distinct addresses printed by `disasm callees:<root>:5` including the root. Intersect them with the containing range starts in `disasm refs:<global>:100000` for the world (`0x233fe78`), country manager (`0x233d8d0`), simulation random generator (`0x2325220`) and random-forbidden flag (`0x1fd10c4`). Each count measures distinct addresses. The search does not measure call frequency. A row can hit several columns.

| Root | Addresses | World | Countries | Simulation RNG | Forbidden flag |
| --- | ---: | ---: | ---: | ---: | ---: |
| Unit graphics `0x1326fd0` | 542 | 11 | 37 | 0 | 2 |
| Unit place `0x1447cf0` | 253 | 6 | 8 | 0 | 2 |
| Port `0x13238b0` | 281 | 3 | 6 | 0 | 0 |
| Province flag `0x1323560` | 250 | 0 | 1 | 0 | 0 |
| Country material `0x131e750` | 168 | 0 | 1 | 0 | 0 |
| Entity creation `0x14fa340` | 160 | 0 | 0 | 0 | 0 |
| Entity destruction `0x14f0c90` | 134 | 0 | 0 | 0 | 0 |
| Entity traversal `0x14f5c40` | 218 | 0 | 0 | 0 | 0 |
| Child update `0x14f3b80` | 212 | 0 | 0 | 0 | 0 |
| Mesh submission `0x15400a0` | 54 | 0 | 0 | 0 | 0 |
| Skeletal worker `0x169bf90` | 106 | 0 | 0 | 0 | 0 |
| Particle update `0x16b57b0` | 171 | 0 | 0 | 0 | 0 |

The two guard hits are `0xd4f390` and `0xd4f570`. Both can set and restore the flag around conditional work. These references alone cannot demonstrate a random draw. The search follows direct calls and outgoing jumps with a depth limit and expands a target on first encounter. Unwind ranges can split one routine. Indirect calls, aliases and pointer arguments can all hide world reads. The arrow illustrates the limit. The consumer needs no world global to read a unit's place.

## Separating the mesh lists

The [presentation path](../../../core/render/src/drawing/meshes.rs) captures completed submissions after the synchronized marker, animation, entity and ambient work. One order per view and pass covers all contributing objects. Extracting only the unit models would change the neighboring parts that share shader state. A ring enters through its final mesh submission, so neither the selection vector nor its unit pointer crosses this boundary. Unit lookup, hit testing, model choice, selection maintenance and event dispatch still require their original synchronization.

The publication holds detail levels, placement indices, exact transforms, pass flags, material words and constant bytes. Presentation binds the original geometry type, texture handles and advancing animation separately. Object and animation retirement each invalidate the binding before another draw can adopt it. These resources still depend on the existing presentation lock and release order. Diagnostic passes retain the synchronized path.

The ordinary and shadow lists frequently contain the same entries. Comparing the ordered object, detail and transform words permits sharing the entire range when every entry matches. For example, a Paris view at height 220 with one French army selected submitted 2,785 opaque entries, one transparent entry and 2,785 shadows across the three views. The 2,744 distinct placements were unchanged. Sharing the equal ranges removed 245,080 bytes from the 1,731,016 bytes of used vector data in the publication and its graphics binding. This measures payload, excluding spare capacity, lookup tables and native resources. It does not measure process memory or frame time.

## Moving more of the producer

| Published together for a campaign and version | Kept on the presentation side |
| --- | --- |
| Province, slot, representative identity with lifetime, resolved model and material keys, colors, pose inputs, state transitions, visibility facts and aggregate icon values | A persistent entity per occupied slot. Match native type reuse, including the branch that skips material assignment, fallback choice and transition order. Resolve the same effective assets and retain the old resources through their last use. |
| Selection class, resolved placement and stable target identity, separate from the slot, with a version for each displayed selection | Selection meshes and their active set. Resolve clicks against the displayed version and validate commands against current units. |
| Per-view order, style values, visibility, both bounds and progress for the same completed route | The exact mesh built after native path and height queries. A route replacement can detach this resource independently of the unit. Keep it until the last view has finished. |
| Ordered creates, replacements, removals and one-shot changes across skipped versions | Native clocks, random streams, animation instances, emitters, event queue, spatial trees and device objects. Wait for jobs, view consumers and event readers before retirement. |

The native marker pass interleaves world decisions with resource creation. Splitting it requires capturing decisions before native side effects and supplying equivalents for live queries. A copied marker would retain unit pointers. Keep the synchronized path for every unresolved case, including event consumers. If an event can change the world, deliver it once in order to the simulation using a stable identity. Never queue its native entity pointers across owners.

## Checks before changing ownership

1. Compare the six arrow draw values bit for bit against a computation from the four copied words and flag on the same frame. Also compare the route samples, style, view order and disappearance on deselection, route replacement and unit deletion. Swap the source of the values only after the drawing path has no remaining access to the live place.
2. Compare an occupied stack as its representative changes, including combat, retreat, embarked units, ports, flag changes and a wrap boundary. Check model keys, material inputs, transforms, selection records and [map icons](../../game/interface/frame-lifecycle.md#where-the-map-icons-are-placed-read-2026-11-10) together. Record the original ordered submissions with stable identities in place of addresses.
3. Match camera, elapsed intervals, initial entity and particle random states and consumption order. A common save and simulation seed leave the performance-counter seeds uncontrolled. Compare bone matrices, particle visibility and sort order, and event records at exact interval endpoints and on wrap. Observe one native update and compare captured outputs. A second update would itself advance state, play sounds and potentially delete objects.
