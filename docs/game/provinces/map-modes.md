# Map modes: switching them and coloring provinces

Baseline 1.37.5. All addresses are RVAs. The original reading used `core/examples/disasm.rs`. The color paths below were rechecked statically against `eu4.exe` and the game's `gfx/FX` shaders on 2026-12-15. "Seen (2026-10-26)" marks observations from before the framework existed. The separate [research evidence](../../research/README.md) covers the framework's own coloring on 2026-10-29, when remote control F1 showed the coloring and canceling restored the map mode.

## The map mode

The map manager (`[[0x233fe78]+0x1e00]`, vtable `0x1cb8460`) holds:

- `+0x2c`: **the current map mode**, i32 (`map_manager::MODE`; the dependency point `0x82205c` reads it in the refresh below).
- `+0x30`: the mode before it.
- `+0x40`: **the secondary option**, i32, which picks what the second layer of province colors shows (below).

The labels' switch `0x822580` names each mode by its localisation key and covers 0 to 0x54: 0 is `MAPMODE_TERRAIN`, 1 `MAPMODE_POLITICAL`, 12 `MAPMODE_UNREST`; 0x25 is "Timeline (WIP)", and 0x49 has no label of its own (it shares `MAPMODE_NOTSELECTED` with the modes past 0x54). The table that picks the secondary option covers only 0 to 0x4c.

`0x12459c0` registers the 54 regular in-game map modes (`0x00`..=`0x0c`, `0x0e`..=`0x24`, `0x34`..=`0x38`, `0x3d`..=`0x40`, `0x43`, `0x45`..=`0x46`, `0x4a`..=`0x4f`) with their button sprites in `[0x2358318]`, which `0x1247340` looks up when `mapmode_more_window` (`0x12449a0`) builds its buttons. Modes `0x25` (timeline), `0x26`..=`0x31` (such as macrobuilder `0x30` and dialog modes `0x26`/`0x31`), `0x50`..=`0x53` (frontend DLC previews), and debug modes are outside that set.

## Initialization and in-game loads

- **Entering a game from the main menu**: the base idler constructor `0x6e8a90` sets `+0x2c` and `+0x30` to `1` (`MAPMODE_POLITICAL`) and `+0x40` to `1`. The map manager constructor `0x803270` leaves `+0x2c` unchanged and clears `+0x460`. When the interface build `0x81af10` runs for a fresh session (`+0x460 == 0`), `0x81d41a`–`0x81d431` calls `0x821ff0(manager, [manager+0x2c], 0, 1)`, so games started or loaded from the main menu open in political mode (`1`).
- **In-game loads (`0x5d0580`)**: before checking the save name, `0x5d05c3`–`0x5d05ce` calls `0x821ff0(manager, 0, 0, 0)`, switching the map mode to terrain (`0`) and pushing the prior mode to `+0x30`. This safely leaves special modes such as timeline `0x25` (restoring hidden UI, fog of war, and timeline state at `0x8221e6`–`0x8222ce` and `0x6ec57e`–`0x6ec66c`) and clears terrain-transition render state (`0x8222d0`–`0x8222f9`). `0x5d0a22` then sets `+0x460 = 1`, which causes `0x81af10` at `0x81d41a` to skip its `0x821ff0` refresh even after rebuilding `mapmode_more_window` (`0x81c503`), and `0x5d0d85` clears `+0x460`. Because nothing restores the mode afterwards, vanilla in-game loads always end in terrain mode (`0`).
- **What the framework does for in-game loads**: `game::menu::leave::load` captures the player's mode before calling `0x5d0580` (`map::mode_before_load`, unwrapping extension coloring's saved mode if coloring is active, falling back from temporary modes to `+0x30`, and otherwise to political `1`), lets `0x5d0580` perform its native terrain reset and rebuild, and on a successful load (`Loaded::Read` with `sessions::last_load_read()`) restores the captured mode via `0x821ff0(manager, mode, 0, 1)` (`force = 1`) so map names, province colors, `mapmode_more_window` (`0x1245160`), and minimap shortcut highlights (`0x1249820`) all match.

## Switching: the refresh

**The refresh** `0x821ff0(manager, mode, reset, force)` is the map manager's method at `+0xc8` (`map_manager::REFRESH`). After some work of its own (a choice by mode passed to `0x10a9be0`, and extra steps for mode 0x25) it calls `0x6ec450(manager, mode, reset, force)`, which:

- **Returns without drawing** when `force` is clear and the mode is already current, unless `reset` is set and the option is not 0, in which case the option is cleared and the map drawn again.
- Otherwise stores the old mode at `+0x30` (unless the two are the same or either is 0x49), stores the new one at `+0x2c`, and sets the option: 0 when `reset` is set or the mode is above 0x4c, else by mode through the byte table at `0x6eca44` and the jump table at `0x6ec9c4`.
- **Mode 12 (unrest) gets option 0x1a** when `0xcfc70(0x233ff98)` answers yes, and option 1 otherwise. `0xcfc70` answers whether one of the game's switches is on (see [provinces.md](provinces.md)); which switch `0x233ff98` is was not worked out (inferred: a DLC's).
- Then calls the renderer `0x10a8c30(renderer, mode, option)`, where the renderer is `[[manager+0x330]+0x360]`, when it is not null.

The suppress-rebels window's constructor `0x1462aa0` switches to unrest through the same method, as `(12, 0, 0)`. It is no way to show the unrest map on its own: before that it calls `0x1c7a60`, which gives the selected army a new mission, whenever the army's mission (`army+0x1f8`, its method `+0x50`) is not of type 0xd (suppressing rebels).

### Separating the mode change from its windows

At `0x8220cc`, EDX holds the label level and EBP holds the requested mode. The call through `0x8220d3` builds labels before the base refresh. The store at `0x6ec4dc` is one of the option writes. The option in the idler is a resolved DWORD, distinct from the input's reset byte. The terrain transition at `0x8222d0` finishes before `0x822300`, where the map modes window at idler `+0x2448` is loaded. At `0x822307` the null check precedes `0x1245160`. The minimap shortcut choice uses the tutorial flag at world `+0x7483` at `0x822330` to select a settings list at `0x822341`. A missing shortcut clears the highlight through `0x12498f0`, and a match goes through `0x1249820`. Both return through `0x8223a4`.

At `0x8220f4`, mode `0x25` enters the timeline and hides windows at `0x8220fd`. Otherwise `0x8221e6` tests the prior mode in EBX and restores those windows when leaving the timeline. Both paths reach `0x8222d0`. Crossing into or out of terrain (mode zero) copies the value at graphical map layer `+0x1338` to `+0x1340`.

In ordered sessions the simulation thread builds labels, updates colors and fog, and applies the terrain transition. The GUI compares the last displayed mode with the published mode to hide or restore windows once, even after skipped publications. It skips the terrain copy and uses the published tutorial flag for the shortcut highlight. Replacing either window requires applying the highlight again even when the mode is unchanged.

## The color texture

Province base colors and secondary colors occupy the top and bottom halves of **one texture**. The game uses a separate full-size map of province IDs to look up these colors. Fog of war and seasonal effects have their own textures.

### Refresh and storage

`0x10a8c30(renderer, mode, option)` in `pdxmaptexturegeneration.cpp` receives the graphical map. The mode switch calls it at `0x6ec685`. The in-game drawing calls it at `0x818652` when either manager flag `+0x34` or `+0x44` is set and the clock has reached `+0x38`, then clears both flags. The manager's subobject at `+0x3c8` also has a method at vtable slot `+0x10` (`0x80c5c0`) that jumps to the renderer at `0x80c5f5` with the current mode and option. The other direct calls and jumps are at `0x10d43ea`, `0x10d7bae`, `0x125958d`, `0x12598db` and `0x125997f`.

The renderer takes the pdxmap at `[renderer+0x58]`, stores the mode at pdxmap `+0x16c8` and the option at `+0x16cc`, then calls `0x12fd9b0(buffer, mode, option)` at `0x10a8c67`. The buffer starts at pdxmap `+0x16d8`.

| Buffer offset | Pdxmap offset | Contents |
| --- | --- | --- |
| `+0x00` | `+0x16d8` | Pointer to four-byte pixels, both layers contiguous |
| `+0x08` | `+0x16e0` | Rows per layer, i32, `ceil(N / 256)` |
| `+0x0c` | `+0x16e4` | Columns, i32, 256 |

`N` counts the 0x230-byte records in the vector at `[0x233fed8]+0x6c0` through `+0x6c8`. Each layer holds `rows * columns` entries. The second begins at `data + rows * columns * 4`. Seen (2026-10-26), the two dimensions were 20 and 256, giving 5,120 entries per layer for 4,942 provinces.

`0x12daa60` allocates and zeroes the two layers, replacing any old allocation. Device restoration (`0x12db730`) resets the pdxmap's stored mode and option to `0x55` and 0, then replaces the layers if the signed field at `[[world+0x2260]+0xb0]` is nonnegative (`0x12db77b`, `0x12db7aa`–`0x12db830`, with `world = [0x233fe78]`). The GPU texture handle lives at pdxmap `+0x1698`. Both device invalidation (`0x12db700`) and the destructor (`0x12da860`) call `0x13042a0` to release and clear the map texture handles. The destructor also frees the CPU pixels.

### Filling, uploading and exporting

1. `0x12fd9b0` calls `0x12f0b40(data, kind, mode)` at `0x12fda1a`. The third argument matters. `0x12fd9d0` copies the mode to `r8d`, and `0x12f0cfd` uses it to index the jump table at `0x12fd6bc`. The kind is 3, or 4 in mode 1 when the settings byte at `[0x242bde8]+0x14a` is set.
2. The fill clears the first layer's unused entries from `N` to the end of the layer, calls `0x12fdcb0(layer, option)` at `0x12fda6c` and clears the second layer's unused entries. The secondary pass also reads the live mode from the world's map manager at `0x12fdd06`–`0x12fdd10`.
3. Back in the renderer at `0x10a8c6c`, the upload covers all columns and twice the row count. A null handle at `0x10a8c91` leads to creation with initial pixels via `[0x1fd1320]` in engine format 0xb. Otherwise `0x10a8d37` calls `[0x1fd1378]` with four bytes per pixel. Its Direct3D 9 implementation `0x16d7e70` returns early for a null wrapper or texture and calls `D3DXLoadSurfaceFromMemory` at `0x16d7f00`. On return at `0x16d7f06`, `eax` holds the HRESULT and `rsi` still holds the source address. The back end releases the surface at `0x16d7f0e` without testing the result.
4. After either route, `0x10a8d3d`–`0x10a8d5d` calls `0x132c050` for each 0x1400-byte record at `[renderer+0x70]` (count `+0x7c`). It updates a bit mask at the start of each record according to the mode, clearing it for mode 0x25.

**Map export** also uses the fill. The calls at `0x812b9b` and `0x10da17b` lead to `0x12fdac0`. It skips mode 0x29 and requires space for four bytes per map pixel. It creates its own buffer with `0x12fd920`, calls `0x12fd9b0` at `0x12fdb21` with option 0 and copies four bytes per pixel from the base layer into the caller's output. The signed 16-bit IDs at `[[0x233fed8]+0x10]` index the colors directly, except that −1 maps to `N + 1` and other negative values to `N`. The exporter frees the temporary pixels without uploading the display texture.

## The secondary colors

`0x12fdcb0(layer, option)` uses one four-byte entry per province in vector order (`[0x233fed8]+0x6f0` to `+0x6f8`, 0x2e10 bytes each, `objects::campaign::map::PROVINCES`). Entry `i` belongs to the `i`-th province of that vector, whose ID is its `+0x20`. Seen (2026-10-26), the IDs equaled the indexes for 149, 151 and 4703. The framework checks this for every province it colors.

The bytes are in memory order B, G, R, A: the game's gradients write them in that order, and seen (2026-10-26), `FF 4B 14 FF` showed blue and `00 C8 FF FF` gold.

### Political colors and occupation

The political branch of the base fill (`0x12f0d48`, mode 1) walks the same vector. It takes the owner tag at province `+0x468`, uses its signed 16-bit index (bits 32–47) in the country table at `[[0x233d8d0]+0x118]` and reads the country's floating-point color at `+0x24f8` (`0x12f0d71`–`0x12f0de1`). The tag can be replaced, and flags at `[province+0x28]+0x228` and `+0x229` and the result of `0x10a52f0` can change the color. At `0x12f0e90`–`0x12f0ee4` the loop multiplies B, G and R by 255, truncates and advances four bytes. **Kind 3 leaves the previous alpha byte in place.** Kind 4 also writes alpha (`0x12f0ecb`). Other modes have their own base fills.

Secondary options 1, 2 and 0x1a share an occupation test (`0x12fe93d`–`0x12fe989`). The owner and controller (province `+0x470`) indices must differ, and either the option must be 1 or the controller must be the [rebels](../military/armies.md) (`0x233d8a4`). An invalid or type 7 controller takes a fixed color (`0x12fe98f`, `0x12fee06`). Otherwise the live mode determines the encoding.

- **Political.** The controller supplies the color at country `+0x24f8` (`0x12febfd`). At `0x12fec28`, `0x12fdbf0` moves blue 15% toward 1 if the controller is the rebels, province `+0x138` is non-null and `0xa95f60` accepts it. The precise predicate is unknown. The writer truncates B and G times 255 but **R times 250** (`0x12fedc9`–`0x12fedfe`, constants `0x1dc18f8` and `0x1dc18f4`). It sets alpha to 255 at `0x12fef3e`.
- **Terrain.** The writer packs three colors into three bytes. Each byte holds one RGB color as `36*r + 6*g + b`, with each digit computed as `trunc(component * 5 + 0.5)` (from `0x12feaa9`).
- **Other modes in this test.** The controller supplies a different color (country `+0x25d0` or `0x452020`), which can be blended with the suppression color by `0x1513b10` before the same 255, 255, 250 conversion.

### Rebel suppression

Of the three options above, **only 0x1a builds the suppression areas**.

- It takes the selected army from the manager's selection at `+0x1b80` (count `+0x38`, the first item through `+0x28`, an army when its method `+8` answers 0), and walks the player's armies in the country's list at `+0xd18` (node: the army at `+0x00`, the next node at `+0x10`).
- For each army whose method `+0x80` says yes it calls `0x1a9890(army, set, unrest out, count out)`, the selected army's provinces going into one hash set and the others' into a second.
- `0x1a9890` goes on only when the army's mission (`+0x1f8`) is of type 0xd. It lists the countries the mission may act in (`0x1c7cf0`, from the army's country), then `0x1c7b40(mission, countries, set, …)` walks the mission's areas (array `+0x30`, count `+0x3c`), and in each area the province IDs from its `+0x88` to `+0x90`. It finds each province at `[0x233fe78]+0x1ca8 + id * 0x2e10`, keeps those whose owner tag (`+0x468`) is one of the countries, adds them to the set with `0x1aa6a0`, and adds up their unrest for the out arguments.
- On the branch without occupation colors, each province gets `FF 4B 14 FF` when it is in the selected army's set, `C8 32 00 FF` when it is in another army's. Otherwise its entry is cleared, and in unrest mode it gets a gradient when `0xa091b0(province, 0)` (presumably its unrest) is positive.

## How the shaders use the layers

The terrain layer at pdxmap `+0x18` points from its own `+0x18` to the texture block at pdxmap `+0x14a0` (`0x12d9f51`, `0x12da27c`). For each enabled view, `0x12db0c0` calls the terrain pass `0x12e6890` at `0x12db2f6` and, when drawing water, `0x12e6fc0` at `0x12db367`. The bindings at `0x12e6ab4`–`0x12e6bda` and `0x12e71d2`–`0x12e728c` match the samplers in `gfx/FX/pdxmap.shader` and `pdxwater.shader`.

| Texture | Offset in block | Terrain slot | Water slot |
| --- | --- | --- | --- |
| `IndirectionMap` | `+0x220` | 7 | 13 |
| `ProvinceColorMap` | `+0x1f8` | 11 | 12 |
| `OccupationMask` | `+0x1c0`, `+0x1b8` or `+0x1c8` | 10 | — |
| `FoWTexture` | `+0x208` | 8 | 8 |
| `MudTexture` | `+0x1a8` | 14 | — |

`0x13043f0`, called from `0x1301b40` and at `0x12db7a5`, expands the raw 16-bit province IDs at `[[0x233fed8]+0x10]` into one three-byte pixel per map pixel (zero, high byte, low byte) and creates `IndirectionMap` in format 9. The separate [fog of war and weather textures](../interface/map-drawing-reads.md#fog-of-war-and-weather-textures) come from `0x12efe40` → `0x12ef5d0` at one eighth of each map dimension. A province color alone says nothing about visibility.

In `standardfuncsgfx.fxh`, `GetProvinceColor` reads `IndirectionMap.xy` and uses `(x, 255*y / (2*rows - 1) + TextureIndex * 0.5)` to sample the color texture. Index 0 selects the base and 1 the secondary layer. `GetProvinceColorSampled` looks up four neighboring map pixels and interpolates the resulting colors. Both passes send `(256, rows)` as `ProvinceColorMapSize` in `pdxmap.fxh`. For `ProvinceIndirectionMapSize`, terrain sends width and height (`0x12e6ce6`, `0x12e6cf6`), while water sends **width twice** (`0x12e71f6`–`0x12e720b`).

### Terrain, color and water

`0x86a40` and `0x86a80` initialize `TERRAIN_SHADER` and `COLOR_SHADER` at `0x1fd7b10` and `0x1fd7b30`. `0x12e4fd0` builds three variants with those defines separately and together (`0x12e521b`, `0x12e5256`, `0x12e5291`). The draw reads the live mode and settings at `0x12db0f1`–`0x12db12f`. It selects a variant and mask at `0x12e6a89`–`0x12e6af9`. The masks are 128 × 128 textures under `map/terrain`, loaded at `0x1303d58`, `0x1303dad` and `0x1303e02`.

- **Selector 0, mode 0** uses `TERRAIN_SHADER` (`+0xa8`) and `occupation_terrain.dds`. After snow and monsoon effects, `calculate_secondary_compressed` decodes the three base-six colors from the sampled R, G and B, weights them by the mask's B, G and R respectively and divides by 6. It adjusts alpha by map X and mask alpha and blends before lighting.
- **Selector 1, all remaining modes including unrest** uses `COLOR_SHADER` (`+0xac`) and `occupation.dds`, except mode 4 uses `checkers.dds`. It lights `0.4 * grayscale(tinted terrain) + 0.45 * base.rgb`. Then `calculate_secondary` blends toward the secondary RGB by `saturate(secondary.a * mask.a)`. The mask repeats at map XZ divided by 8, producing stripes across province interiors.
- **Selector 2, political mode with the settings byte set** uses both defines (`+0xb0`) and `occupation.dds`. The combined shader takes the terrain branch where sampled base alpha is below 0.82 and the color branch elsewhere.

All three apply shadows, distance fog and terra incognita after the blend. The water shader flips the vertical coordinate and blends **layer 1** into water RGB using only `saturate(secondary.a)`, without the occupation mask. It applies ice afterward.

## What the framework does

[Prepared drawing](../../../core/render/src/drawing/colors.rs) copies both layers after the native fill and any extension overrides. The full image, its dimensions, mode and option travel with the frame's border inputs. The OS main thread submits a scheduled transfer before recording the view. Explicit mode switches, first creation and inline draws submit at their original sites. With [device commands recorded](../interface/rendering-architecture.md#device-commands-in-harmony), the drawing thread updates an existing texture before the draws that use it. Repeated views reuse the texture. The [scheduled transfer](../../../core/render/src/drawing/textures.rs) remains available for retry if the copy fails.

`map.rs` colors provinces without touching any army or mission: it switches to the unrest mode and overwrites the second layer's entries for its provinces after the game has written them.

- **Points**: it observes the fill `0x12fd9b0` (before, to note the buffer, its size, mode and option, and after), the secondary colors `0x12fdcb0` (after) and the renderer `0x10a8c30` (after), and calls the refresh `0x821ff0`, checked to be the map manager's method `+0xc8`.
- **Coloring**: it saves the current mode (only 0 to 0x4f), then calls the refresh as `(manager, 12, 0, 1)`. After the secondary colors, when the fill around them has mode 12 and option 26 (0x1a), the layer passed is the fill's data plus one layer, and the province vector fits in a layer, it writes each province's 4 bytes at `layer + id * 4`. It writes them again on every redraw of that mode while its colors are set.
- **Forcing**: `force` is set because a refresh to the mode already current returns without drawing.
- **Confirming**: the refresh succeeds only when the mode reads back, the fill was seen with that mode, the renderer returned for it, the colors were written (when coloring) and nothing unwound.
- **Restoring**: clearing calls the refresh with the saved mode, `(manager, mode, 0, 1)`, whatever mode the player chose in between. At a session change it restores the saved mode when the same map manager is still in mode 12, and otherwise redraws the current mode.
- **Thread**: it calls the refresh at a safe point, on the main thread, and the fill, the secondary colors and the renderer run inside that call on the same thread. Seen (2026-10-26): the mode request, the renderer, the fill and the secondary colors all ran on one thread, the one the game's interface runs on.
- The colors a refresh reads are borrowed from the game: the buffer and the province vector are read anew at every pass and never kept.

## Seen in the running game (2026-10-26)

- A switch to the unrest mode as `(12, 0, 0)` reached the renderer with option 26, so the switch at `0x233ff98` was on in that game.
- Writing `FF 4B 14 FF` into the entries of provinces 149 and 151 after the secondary colors, in mode 12 with option 26, showed blue stripes in exactly those provinces. A refresh to the saved mode 1 with `force` set then brought back the political map unchanged.
- Sets of 28, 66 and 107 provinces around province 149 drew the same way, the center in `00 C8 FF FF`.

## Not known

- When the switch at `0x233ff98` is off, the unrest mode gets option 1, and the framework, which writes only under option 26, reports the refresh as not confirmed. This is read from the code and was never seen.
- The provinces the framework does not color keep the unrest mode's own colors (a gradient of their unrest), and the first layer is the unrest mode's.
- The colors go when the player chooses another map mode while they are set; the framework does not hear it, and restoring returns to the mode saved when coloring began.
