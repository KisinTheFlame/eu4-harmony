# A test game's claim follows the game's lifetime

A standalone test game's claim is created automatically by `cargo xtask game start` and released automatically when that game ends — whether the user quits, the game crashes, startup fails, or `cargo xtask game stop` ends it. The manual `cargo xtask game claim` and `cargo xtask game release` subcommands are removed. Multi-launch internal runs (`cargo xtask scenario` and `cargo xtask saves generate`) continue to hold a runner-owned claim across restarts and post-crash log inspection until `play_within` releases it. This supersedes the manual claim/release lifetime of ADR test-games-have-no-limit-or-lease.

Manually claiming before `start` and releasing after `stop` or quit left stale claims in `claims.json` whenever a player closed an interactive test game from the UI, a game crashed, or a session forgot to run `release`. Binding the claim's lifetime directly to the test game eliminates idle stale claims while still preserving logs, crash folders, and `game-ends.tsv` in `kept\` for seven days.

## Considered Options

- **Keep manual `claim` and `release`, with optional auto-claim in `start`**: preserves two lifecycles in the CLI and still leaves idle claims behind when callers use the old flow.
- **Remove `claim`, keep `release` as manual cleanup**: adds a subcommand whose only purpose is recovering from bugs; instead, `follow.exe` releases on exit and `status`/`start`/`stop` automatically reap any orphaned claim whose game and follower are both gone.
- **Bind standalone claims to the game's lifetime (chosen)**: `start` claims and starts in one command, `follow.exe` detects vanilla return-to-main-menu restarts (via child `eu4.exe` process parentage and pipe handover) and auto-releases once the game genuinely exits, `stop` ends and releases atomically, and `status`/`start`/`stop` reap orphaned claims if a follower was killed externally.

## Consequences

- `cargo xtask game` exposes `start`, `stop`, and `status`; `claim` and `release` fail with a message pointing to `start` and `stop`.
- `claims.json` records optional `runner`, `follower`, and `releasing` process identities so concurrent `stop`, `follow.exe` auto-release, and stale reaping never race on `keep_and_remove`, and `follow.exe` never releases a runner-owned scenario claim mid-run.
- When a vanilla restart spawns a replacement `eu4.exe` before exiting with code 0, `follow.exe` adopts the child `eu4.exe` immediately and keeps the claim active; a normal quit to desktop has no child `eu4.exe` and auto-releases within seconds.
- Any startup failure before launching `eu4.exe` discards the claim cleanly; a crash or timeout after launch preserves logs and crash folders in `kept\` before returning the error.
