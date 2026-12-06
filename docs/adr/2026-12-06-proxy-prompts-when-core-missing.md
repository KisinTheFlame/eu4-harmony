# Prompt the player when `version.dll` cannot find or load the core, and search fallback Steam libraries

When Harmony's `version.dll` proxy cannot find `eu4-harmony\eu4_harmony_core.dll` beside itself or in Harmony's official Steam Workshop items — or when `LoadLibraryExW` or `eu4_harmony_bootstrap` lookup fails — the proxy logs the failure into `proxy.log` and displays a localized native Windows warning message box (`MessageBoxW`, loaded dynamically from System32 `user32.dll` only on this cold path) before letting `eu4.exe` continue unmodified. Unattended launches (`-harmony_hidden`, `-harmony_test_game`, or explicit `-harmony_core`) never display a dialog.

In addition, Workshop core lookup (`eu4_harmony_folders::default_core_places`) and install-channel detection (`install_channel`) check the game's own Steam library first and fall back to other Steam libraries listed in `HKCU\Software\Valve\Steam\SteamPath` and `steamapps\libraryfolders.vdf`, still restricted to Harmony's compiled-in official Workshop item IDs.

This supersedes the consequence of [ADR the-framework-ships-on-the-workshop](2026-11-11-the-framework-ships-on-the-workshop.md) that leaving `version.dll` in the game folder after unsubscribing runs silently.

## Considered Options

- **Keep silent fallback when the core is missing**: avoids prompting players who unsubscribed without deleting `version.dll`, but players who only copy `version.dll` from a manual release archive, whose antivirus quarantined the core, or whose game and Workshop folders sit in different libraries see Harmony silently fail to load with no clue why.
- **Only prompt when a Harmony mod is enabled in the playset**: requires parsing Paradox launcher SQLite/JSON playset files inside `version.dll`, still misses players using Harmony solely for fonts/performance/no-restart without any extension mods, and adds unnecessary complexity to the proxy.
- **Static import of `user32.dll` in `version.dll`**: simpler, but pulls `user32.dll` into every process that maps `version.dll` (including non-GUI launcher helpers) instead of keeping the proxy's import surface minimal.

## Consequences

- Players who move or copy only `version.dll` without `eu4-harmony\` (or without subscribing to the Workshop item) immediately see an actionable warning in their language before EU4 creates its window, instead of launching unmodified without explanation.
- Players whose EU4 folder is outside `steamapps\common\` or in a different Steam library from their Workshop content still load Harmony's official Workshop core automatically.
- Temporarily disabling Harmony (for example for multiplayer) is done by moving or deleting `version.dll` from the game folder, and documentation and in-game notices reflect that.
