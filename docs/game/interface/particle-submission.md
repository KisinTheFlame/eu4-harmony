# Particle submission

In EU4 1.37.5, the [entity update](frame-lifecycle.md#entity-update-submission-and-lifetime) produces both a list for drawing and a latch for the [particle step](frame-lifecycle.md#3d-skeletal-animations-and-particles-in-capplicationupdate-read-2026-12-13). The list survives that step. The step consumes the latch.

## Attachment ownership

The root test in `0x14f5c40` selects the first eligible camera. After the optional [mesh submission](scene-mesh-submission.md#submitting-a-mesh), `0x14f7f95` tests the entity manager flag at `+0xa0`. A set flag enables the attachment loop over entity `+0x80..+0x88`. Each pointer leads to a record whose first word may be null. For a non-null object, `0x14f7fd6` calls slot `+0x78` with the parent's view index. Skipping the model because its state finished still reaches the attachment loop. The recursive child path in `0x14f3710` uses the same view and flag, without a new frustum test per attachment.

For particle objects (vtable `0x1d99c90`), this slot is `0x15a75d0`. It takes the type at object `+8` and the signed 16-bit type index at type `+0x38`. Each view at `0x2367f40` has a 0x18-byte vector header. Each 0x20-byte record contains a type pointer and a vector of object pointers at `+8`. Type construction in `0x1586bc0` appends a record to each of six views and stores the resulting index. The map uses views 0 through 2. Submission appends the object and sets the byte at `[object + 0x58] + 0x55`.

## Activation and drawing

`0x14fc550` writes entity `+0xe8` and mirrors the flag into bit zero of each attached object's `+0x50`. On a change it calls slot `+0x40`. The particle implementation `0x15a7540` copies that bit into instance `+0x54`. An enabled instance can therefore be outside the current view, and a submitted object can be disabled.

`0x14dcd30` calls `0x15a79a0` after the transparent scene meshes. The loop loads the list base at `0x15a7c33` and again at `0x15a843f`, with three pointer words per view in R9. It skips empty types and preserves submission order within a type. It tests bit zero at object `+0x50` and reads the live instance at `+0x58`. When `0x16b8180` finds a matching emitter flag, the object scale at `+0x60` modifies the type value at `+0x30`. The instance supplies the emitter data and transform to `0x16b7df0`. The list owns neither. The particle object's deleting destructor `0x15a74e0` destroys the instance through `0x16b79a0` before releasing the object.

The depth sort in `0x16b16a0` tests activation independently of the consumed latch. It sorts active emitters using the one position and direction supplied to the manager, including when the map draws wrapped views.

Both this sort and the particle step read instance `+0x54`. The draw uses the object's enabled bit instead. When a camera change reveals a previously hidden attachment, the [projection](../../../core/render/src/drawing/particles/projection.rs) can temporarily activate its instance for both workers. It restores only bytes it changed during that turn. A callback may have already activated the instance after capture.
