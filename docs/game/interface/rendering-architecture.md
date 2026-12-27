# Presentation


**The graphics back end** (`pdx_gfx`).

- **The function table.** The back end is not a class: it is a table of 81 function pointers at `0x1fd10f8`–`0x1fd1378`. Its contents in `.data` are the DX9 functions. `0x16c1480` rewrites every slot when the command line names a renderer, and only `-opengl` gives OpenGL.
- **The device.** It is made with `Direct3DCreate9Ex` and `CreateDeviceEx` (`0x16d8ed0`), or plain Direct3D 9.
- **Vertical sync.** `CGraphicsSettings` (`[[0x242bde8]+0x40]`, constructed by `0x1565ac0`) defaults `vsync` (`+0xd5`, u8) to `1`. Startup (`0x155a6a0`) reads `vsync` from `settings.txt` (`0x1566e00`, token `0xf6`), then overwrites `+0xd5` from the launcher's Clausewitz-syntax `pdx_settings.txt` (`0x1573c10` → `0x1572b90`, comparing `"Graphics"`/`"vsync"` against `"yes"`). `CSystemSettings::Save` (`0x155a590`) saves the embedded `CPdxSettings` at `settings+0x10` via `0x15740d0` (whose entries list sits at `+0x18`, `0x15740fe`; it only calls `0x1574960` to ensure `fullscreen_resolution`, `windowed_resolution`, and `display_mode` exist before walking existing entries through `0x1572f50` and serializing via `0x15729d0` with unquoted `value=yes`/`value=no`, throwing an MSVC C++ exception if `pdx_settings.txt` cannot be opened) and writes `settings.txt` (`0x1567130`). Vanilla's in-game video menu (`menu_settings_VIDEO`, `0x10ded90`, `0x10e06e0`, `0x10e84f0`) exposes no VSync control. `CGraphics::Init` (`0x14d9a20`) loads `CGraphicsSettings*` from `graphics+0x508` (`0x14d9b25`), copies `+0xd5` (`0x14d9b36`) into the device-creation struct (`+0x1c`), and stores the returned renderer at `graphics+0x88` (`0x14da36b`); `0x16d8ed0` (at `0x16d903d`) translates `+0x1c` into `D3DPRESENT_PARAMETERS.PresentationInterval` at `renderer+0x6c`: `1` (`D3DPRESENT_INTERVAL_ONE`) when nonzero, or `0x80000000` (`D3DPRESENT_INTERVAL_IMMEDIATE`) when zero, with `SwapEffect = D3DSWAPEFFECT_DISCARD` (`1`).
- **The interface over it** is in the style of Direct3D 10 (inferred from what its slots set): blend, depth and rasterizer state objects, input layouts, and shader constants kept in memory.
- **Shaders.** They are the `gfx\FX\*.shader` files, built through HLSL (`0x16fa460`, compiled with `D3DXCompileShader` and cached in `shadercache\dx9\`) or GLSL.
- **Present** is the slot at `0x1fd1300`, `0x16d4db0`.
- **Simple DX9 entries.** In the initial table, `0x1fd1200` returns the embedded context at renderer `+0x20` (`0xcf460`). `0x1fd1130` returns true (`0x8f440`), `0x1fd1258` returns false (`0x8f450`), and `0x1fd1220` and `0x1fd12b0` return zero (`0x8f480`). `0x1fd1248`, `0x1fd12c0` and `0x1fd12c8` return immediately (`0x955a0`). The [lazy texture path](gui-drawing.md#what-the-drawing-reads-and-writes-as-it-draws) still takes its own lock.

| Slot | DX9 function | What |
| --- | --- | --- |
| `0x1fd12d8` | `0x16d8ed0` | Make the device |
| `0x1fd12e8` | `0x16d96f0` | Release the device |
| `0x1fd12e0` | `0x16d8e20` | Is the device lost |
| `0x1fd1308`, `0x1fd12f8`, `0x1fd12f0` | `0x16d4bb0`, `0x16d4a40`, `0x16d4b20` | Before, during and after a device reset |
| `0x1fd1290`, `0x1fd1298` | `0x16d4e00`, `0x16d4e50` | BeginScene, EndScene |
| `0x1fd1168`, `0x1fd1208` | `0x16d4f00`, `0x16d4e90` | Draw indexed, draw |
| `0x1fd11f0` | `0x16d8560` | Bind a texture ([font-textures.md](font-textures.md)) |
| `0x1fd1320`, `0x1fd1330` | `0x16d7de0`, `0x16d80f0` | Make and destroy a texture |
| `0x1fd1360` | `0x16d8ca0` | Set the render target |
| `0x1fd1300` | `0x16d4db0` | Present |

**The graphics object** `[0x23494b8]` (`graphics.cpp`, made by `0x14d9a20`).

- It holds:
  - the renderer `+0x88`;
  - the sprite and font types `+0xe8`;
  - the 2D scene;
  - the texture manager `+0x480`.
- The [device check and reset](#device-check-and-reset) gate scene submission. The in-game frame can already have updated ambient sound and map colors by then.

**The in-game frame.** `0x8137c0` runs:

1. input (`0x830fd0`);
2. the commands and time (above);
3. the engine's services and the GUI's update (`0x14c5810`);
4. drawing (`0x8183b0`), in this order:
   1. the ambient sound check, then the map mode's colors when due;
   2. the device check;
   3. the map's off-screen passes;
   4. BeginScene and Clear;
   5. **the 3D map** (`0x10a59a0`): the map's layers, the map names and the 3D scene, once for each copy of the camera where the map wraps;
   6. the sky and post-processing, then up to four [combat result views](map-drawing-reads.md);
   7. **the GUI** (`0x14dd010`, `0x14dd540`);
   8. debug and status text;
   9. EndScene;
   10. Present.

The main menu's frame draws the same way, without units and overlays. The mouse cursor is a Windows cursor (`gfx\cursors\`, `SetCursor`; inferred: it is not drawn into the frame). The framework UI is drawn in the Present hook, after the game's EndScene ([safe-points.md](../day/safe-points.md)).

## Device check and reset

For 1.37.5 on DX9. The renderer at graphics `+0x88` contains the device at renderer `+8`. Graphics construction (`0x14d9a20`) publishes the graphics pointer, calls the device factory at `0x1fd12d8` (two call sites) and uses the same restoration routine as a successful reset. The DX9 factory `0x16d8ed0` has paths for both Direct3D 9Ex and 9. The [application's normal exit](../program/startup.md) can skip graphics destruction. When the destructor `0x14dad30` does run, it calls slot `0x1fd12e8` (DX9 `0x16d96f0`) and clears the graphics global.

Both calls in the factory pass behavior flags `0x44` (hardware vertex processing and `D3DCREATE_MULTITHREADED`). The 9Ex path sets the flags at `0x16d911f` and the 9 path at `0x16d9177`. The returned renderer and the success byte at the second argument are separate outputs. A non-null renderer alone does not establish successful creation.

The six direct calls found to `0x14df050` are in `0x8183b0`, `0x10d4390`, `0x1179740`, `0x11bb450`, `0x11bb4f0` and `0x1256e20`. The device test `0x16d8e20` maps success to 0, D3DERR_DEVICENOTRESET to 2 and other nonzero results to 1.

| Input to the check | Effect on graphics state and return |
| --- | --- |
| Result 0 | Set byte `+0x530` to 1 and return true. |
| Nonzero result with byte `+0x530` set | Sleep for 1,000 ms, clear the byte and return false, even if the test returned 2. |
| Result 1 with the byte clear | Return false. |
| Result 2 with the byte clear | Invalidate, call slot `0x1fd12f8`, restore only on success and then write the word `0x0101` at `+0x530`. The check returns false on this invocation even after a successful reset. |

Invalidation (`0x14ddc70`) walks the graphics buckets (count `+0xec`, table `+0xf0`, object slot `+0x60`) and the listener vector (`+0x518..+0x520`, slot `+8`). It releases the two resources at `0x2349628` and `0x2349610` when present, then calls the back end's before-reset slot. On DX9, `0x16d4bb0` releases and clears renderer `+0x10` and `+0x18` and calls through `+0x1c8` when present. Reset (`0x16d4a40`) calls the device with the parameters at renderer `+0x30`, sets renderer `+0x132` even on failure and on success clears the buffer counts, shader set pointer and 16 pixel sampler pointers among other cached state. Restoration (`0x14ddd50`) calls the back end first (`0x16d4b20` reacquires surfaces and binds states), then visits the bucket objects' `+0x68` and listeners' `+0x10`, then calls `0x15a7640`. The full set of listener targets remains open.

The `fullscreen` console command record at `0x1fc8420` points to `0xe7b730` at offset `+0x38`. It toggles the byte at graphics `+0x508` → `+0x100`, invalidates, logs “Reset occurred.”, restores and sets the same word. Listeners can therefore [release GUI resources](gui-drawing.md#dx9-resource-lifetime) without calling the device reset slot or executing its cache clear.

## Scene and presentation boundaries

The scene is stateful. DX9 BeginScene (`0x16d4e00`) also binds a default blend state and clears the cached shader set pointer at renderer `+0x108`. EndScene (`0x16d4e50`) calls the device. The sky routine `0x10a5f30` tail-calls `0x10a6130`. With settings `+0x13d` enabled, the latter ends the current scene, can render into intermediate targets and begins a scene again for the composite. This code also reads map dimensions and a block at map database `+0x1ae0..+0x1b3f`. A scene pair can cover only part of a frame.

DX9 Present (`0x16d4db0`) writes renderer `+0x132` and returns zero on failure or the occluded result. The ordinary wrapper `0x14ddc40` gates the call on graphics `+0x530` and writes the result back there. These are two different bytes. Seven references to slot `0x1fd1300` were found in the exception-directory ranges.

| Site | Caller and condition |
| --- | --- |
| `0x14ddc52` | The wrapper called by in-game drawing and the front end. |
| `0x470ab7` | Cursor managers `0x470860` and `0x4708d0` call `0x470980`. With `0x233ff4f` set and the required GUI objects present, its show branch draws the second GUI tree and can present. See [cursor handling](input.md). |
| `0x10b38da` | `0x10b3600` with a nonzero third argument and a loading texture draws the first GUI tree in a scene and can present. With a zero third argument it calls the font's `+0x50` method instead. The canal call at `0x78f0b9` passes zero. |
| `0x11798a8`, `0x11bb4d3`, `0x12579f2` | Separate tails in `0x1179740`, `0x11bb450` and `0x1256e20` after their own scene operations. All three check and update graphics `+0x530`. |
| `0x15a73a0` | The shadow path `0x10a55c0` → `0x15a7020` can call Present when `0x233ff2a` is set. It resumes at `0x15a73a6` to restore its render target and ignores the returned byte. Its use in ordinary play is unverified. |

## Resource updates and copies

Several DX9 slots change an existing resource through its own COM interface or through D3DX. Recording only the device's state setters and draw calls misses these writes. In particular a [font buffer](gui-drawing.md#string-lifetime-and-vertex-reuse) can supply one draw and then take new vertices before the next draw.

| Slot | DX9 function | Operation |
| --- | --- | --- |
| `0x1fd1190` | `0x16d6640` | Write a vertex buffer at the byte offset in argument 5. A negative count takes the full capacity. Otherwise take the smaller of count and capacity. |
| `0x1fd1318` | `0x16d66f0` | Concatenate segments from parallel pointer and vertex-count arrays. Arguments 5–7 supply segment count, byte offset and lock mode. The lock size caps the total at capacity, but the copy loop uses the individual counts unchanged. |
| `0x1fd1278` | `0x16d7030` | Write two-byte indices at offset zero. A count of zero or less takes the entire index buffer. |
| `0x1fd1378` | `0x16d7e70` | Get mip level zero, call `D3DXLoadSurfaceFromMemory` through `0x1b670d8` and release the surface. The source format is fixed at `D3DFMT_A8R8G8B8` even though the pitch is width times argument 5. |
| `0x1fd1288` | `0x16d8820` | Get render target zero, then use `StretchRect` to copy it into the destination texture's first level. |
| `0x1fd1358` | `0x16d88c0` | Copy between textures with `StretchRect`. Prefer the source surface at wrapper `+0x18` when present, otherwise use its first level and skip a self-copy. |
| `0x1fd11f8` | `0x16d50e0` | Lazily create a line object at renderer `+0x1c8`. Set width, begin, draw the point array with the packed color, then end. |
| `0x1fd1340`, `0x1fd1158` | `0x16d9750`, `0x16da460` | Save a copy of the back buffer or a texture through D3DX. Both need the results of earlier drawing. These are separate from [Harmony's screenshot](screenshots.md). |

All three buffer writers test usage bit `0x200`. When set, mode 1 selects discard and other modes select no-overwrite. Otherwise the lock flags are zero. The native writers return no copy result to the caller.

The line helper takes a width in XMM2, a pointer to pairs of floats in R9 and four color floats through the fifth argument. It multiplies each channel by 255 and truncates before packing ARGB. The calls at `0x6ebf25`, `0x141441c` and `0x14144a8` pass 5, 1 and 50 points respectively. Harmony copies only the indicated points and uses a private line object created through `0x1b67108` on the drawing thread. The native screenshot calls at `0x81231f` and `0x10d99f4` and the texture save path through `0x10c9f66` instead need an immediate result. They finish pending work before the original file operations run on the caller.

## Device commands in Harmony

With the drawing speed-up active on DX9, [Harmony records device commands](../../adr/2026-12-16-record-device-commands-for-the-drawing-thread.md) below the native renderer's caches. After successful creation the renderer's `+8` holds a [private device view](../../../core/render/src/d3d9/front.rs). The real device and its method table stay intact. A resource's `GetDevice` still returns the real interface. This matters for [font page writes and text alignment](font-textures.md#threads).

The producer runs the native scene, including all calls back into the GUI and all changes to the renderer's cached bindings. It tracks scene nesting, render target zero, the viewport and the first four vertex shader constant registers. This lets a nested BeginScene fail immediately, a target switch reset the viewport and a text lookup read the projection just set for its target even when the device is still working on an earlier view.

The [ordered stream](../../../core/render/src/d3d9/stream.rs) retains the actual COM resources and copies the payload of each update. It can seal a batch before Present when the recording reaches 16 MiB. A single larger transfer stays intact. The [scheduler](../day/frame-scheduling.md#off-main-thread-single-player-simulation) limits outstanding batches. A write that cannot be recorded safely, such as a texture source with a different pixel stride, waits for outstanding work before running inline. The native renderer can omit unchanged bindings and later frames can sample earlier writes. A held frame therefore flushes recorded changes even when it skips presentation.

The [framework UI](../../../core/framework_ui/src/d3d9.rs) contributes geometry, clip rectangles and an immutable version of its font page. The drawing thread owns the corresponding state block and dynamic texture. Commands for late tooltips follow the framework UI and precede [screenshot readback](screenshots.md). The loading thread bypasses these main-thread steps.

The return byte from a queued Present means the stream accepted the frame. The drawing thread calls the real device and reports the HRESULT. The main thread collects [completed results](../../../core/render/src/present/submission.rs) at application frame entry while the stream is active and after draining the stream at transitions. It updates renderer `+0x132`. A failed ordinary or loading presentation can clear graphics `+0x530` before the application reads the graphics pointer at `0x14c26b3` and the status byte at `0x14c26c6`. The shadow call cannot change this byte. A later success leaves the native device check in charge of restoring it. Only an unattended window accepts occlusion as success.

Invalidation drains the stream and retires dependent resources even if no device Reset follows. The actual Reset stops playback and clears recorded state. Playback resumes only on success. The game retains ownership of the final device reference. The framework detaches its view before native release or on early exit.

A [synchronous window message](../day/frame-scheduling.md#off-main-thread-single-player-simulation) can retire the device during a wait. The [queue](../../../core/render/src/d3d9/stream/queue.rs) checks its generation after waking and checks for newly recorded commands before it reports an empty stream. If the generation changed, a waiting device call must abandon its old arguments even if a new device is already available.

## World inputs inside drawing

At `0x818614`, before the device check, the in-game drawing routine calls `0x6e7a50` when the settings float at `+0xb4` exceeds −0.01. The ambient update increments a counter and, when its old value exceeds five, resets it and selects the country from world `+0x1e60` or `+0x1e68`. It samples the map grid through the database's `+0x6d8` and `+0x6c0` and updates gains. This is a side effect of entering drawing, including frames that later fail the device check.

The viewer load at `0x6e7ac2` precedes the 13 camera samples. For each in-bounds sample, `0x6e802c` resolves the static geometry. At `0x6e8039` the game follows its `+0x38` province pointer for discovery. At `0x6e8082` it selects terrain from geometry `+0x30` and the alternate terrain list, then counts a winter sample at `0x6e80d1` if the province's signed `+0x580` value is positive. The resulting winter fraction weights the sounds played by `0x6e84c0`. In ordered single-player sessions the [GUI thread](../../../core/render/src/drawing/prepare/sound.rs) skips viewer selection and uses the geometry ID at `+0x150` to read discovery and winter from the current publication. Missing and undiscovered samples contribute to neither count.

The [terrain and tree camera calculations](drawing-boundaries.md) have narrower inputs than their consumers. Terrain drawing (`0x12e6890`) tests mode 4 through world `+0x1e00` → `+0x2c`. Both tree drawing (`0x12e9130`) and the tree shadow pass (`0x12e9b00`) test for mode 0 or for mode 1 with settings `+0x14a` enabled. The [minimap](minimap.md) generates its own complete image. The optional marker pass queries units, countries and relations before the texture upload. The daily refresh calls `0x10b6c50` at `0x833b7d`. Its update of an existing texture uses slot `0x1fd1378` at `0x10b7e70`.

## Map, GUI and input

**The map.** The graphical map (`eu3graphicalmap.cpp`) is the application's `+0x360` (the in-game frame reads `[[idler+0x330]+0x360]`), so the main menu shows the same map behind its pages. Its renderer, the "pdxmap", is at its `+0x58`.

- **The pdxmap's layers**, each found by the effects it loads:

  | Offset | Layer |
  | --- | --- |
  | `+0x18` | Terrain and water |
  | `+0xe8` | [Trees](map-vegetation.md) |
  | `+0x1160`, `+0x11e8` | [Rivers and canals](canal-rendering.md) |
  | `+0x1270` | Borders |
  | `+0x1398` | [Straits](map-vegetation.md) |
  | `+0x13e8` | Lakes |
  | `+0x1440` | Sky |

- **[Map labels](map-labels.md).** The graphical map holds province and sea names at `+0x4e8` and map mode names at `+0x590`. For each enabled view the renderer selects the active records and vertex pages of each layer.
- **Map modes.** There are 85 (0–0x54).
  - A change goes through the idler's `+0xc8` (`0x821ff0`) to `0x10a8c30`.
  - That function fills a two-layer province color texture: the colors (`0x12f0b40`, through `0x12fd9b0`) and the stripes over them (`0x12fdcb0`) ([map-modes.md](../provinces/map-modes.md)).
- **Picking** (`0x833360`): the screen point becomes a map position (`0x10a3e50`), and the province ID grid gives the province. The camera is in [camera.md](camera.md).

**The GUI** (`clausewitzlib\graphics`).

- **Types and windows.** A `.gui` file is read into types: `windowType`, `guiButtonType`, `instantTextBoxType` and so on, made by the factory `0x14eac80` by token. A `.gfx` file is read into sprite and font types. A window is made from a type by name ([ui-injection.md](gui-loading.md)).
- **The GUI manager** `[0x23494f0]` (vtable `0x1d58108`) holds the types, makes windows and sends input to them (`0x14e9a70`, by the event's kind). A handled event is marked so that later handlers skip it.
- **Draw and click order.** Visible windows are drawn from one ordered table, which hit testing walks too (inferred: so what is drawn on top is clicked first).
- **Views.** A view is a C++ class in `eu4\source\graphics`:
  - it makes its root window;
  - it finds its children by name;
  - it binds callbacks to them;
  - it refreshes them every frame ([notice-window.md](window-construction.md), [interface-bindings.md](interface-bindings.md)).

  The fourteen country-view tabs are made by `0x81ecf0`.

**Input.**

- SDL's events are queued on the current idler (in a game at its `+0x1208`).
- `0x830fd0` offers each event, in order, to: a modal window, the GUI manager, the graphical map, the idler itself, the camera, then the hotkey listeners.
- The hotkeys are `[0x23494d8]` (`hotkeymanager.cpp`), with the player's bindings in `shortcuts.txt`.
- Keyboard focus and text: [text-input.md](text-input.md).

**Sound.**

- SDL's audio: its own thread mixes, and AudioUpdateThread refills the buffers.
- Sounds and music are declared in `.asset` files; sounds are `.wav` and music is `.ogg`.
- `eu4sound.cpp` and `musicmanager.cpp` are the game's side.
- The mixer `0x16a6c20` takes each playing sound's gain as master × its category (`+0x978` times `+0x97c` or `+0x980` of the audio object) × the sound's own, rounds it times 128 into SDL's volume, at least 1 for a gain above zero, and calls `SDL_MixAudioFormat` for it (`0x1735360`, which jumps through SDL's jump table at `0x1fb0000`; the body is `0x17458b0`). Measured levels: [The music volume the mixer passes to SDL](../../research/mechanics-evidence.md).
- The volumes come from the settings at `[[0x23494e8]+0x28]` (also `[0x242bde8]`): master `+0xb4`, a factor `+0xb8` (100 in every run so far), effects `+0xbc`, music `+0xc0`, ambient `+0xc4`, in percent. The application frame pushes `+0x978` = master × factor, `+0x97c` = effects and `+0x980` = music, each × 0.01, when they changed (`0x14c2730`). Before that runs, as the main theme is first played, the music's gain is master × music × 0.0001 (`0x202296`). The map's ambient sound takes ambient × master × 0.0001 into its terrain gains (`0x6e80ee`). The game asks SDL for 44.1 kHz, `AUDIO_S16LSB`, two channels and 1024 frames, allowing no change (`0x16a68ed`).
