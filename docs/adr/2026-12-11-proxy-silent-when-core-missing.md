# Run silently when `version.dll` finds no core, and prompt only on load failures

When Harmony's `version.dll` proxy finds no `eu4-harmony\eu4_harmony_core.dll` beside itself or in Harmony's official Steam Workshop items across Steam libraries, it logs the searched paths into `proxy.log` and lets `eu4.exe` continue unmodified without displaying a message box. When a core DLL is found at one of those locations but `LoadLibraryExW` fails or `eu4_harmony_bootstrap` is missing, the proxy still logs the failure and shows the localized native Windows warning message box (unless running unattended; an explicit `-harmony_core` launch skips those locations and never displays a message box).

This supersedes the missing-core prompt of [ADR proxy-prompts-when-core-missing](2026-12-06-proxy-prompts-when-core-missing.md) and restores the consequence of [ADR the-framework-ships-on-the-workshop](2026-11-11-the-framework-ships-on-the-workshop.md) that unsubscribing leaves the game unmodified with an inert `version.dll` in the game folder. Multi-library Workshop lookup and load-failure message boxes from ADR proxy-prompts-when-core-missing remain in effect.

## Considered Options

- **Keep prompting when no core is found**: catches a manual install where only `version.dll` was copied or an antivirus that silently deleted the DLL, but interrupts every vanilla start for players who unsubscribed from Harmony (including to play multiplayer) without removing `version.dll`.
- **Inspect Steam's `appworkshop_236850.acf` or leftover folders to distinguish unsubscribing from partial installs**: relies on parsing undocumented Steam metadata whose cleanup can lag behind unsubscribing, and still cannot tell a manual install missing `eu4-harmony\` apart from an unsubscribed Workshop install.
- **Remove all message boxes from `version.dll`**: keeps the proxy minimal, but hides actionable failures when the core DLL is present and blocked by security software or corrupted.

## Consequences

- Unsubscribing from Harmony on the Steam Workshop immediately returns EU4 to vanilla silently even if `version.dll` remains in the game folder, and multiplayer guidance in the README, Workshop descriptions and disabled Multiplayer button tooltip again includes unsubscribing as an option alongside moving `version.dll` out.
- Players whose core DLL is present but blocked by antivirus or incomplete still receive a localized Windows warning message box before EU4 creates its window.
- A manual install that copied only `version.dll` without `eu4-harmony\` runs vanilla silently; the user folder's `eu4-harmony\logs\proxy.log` still records the searched paths for troubleshooting.
