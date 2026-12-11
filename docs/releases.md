# Releases

Merging a version PR into master requests a GitHub Release. GitHub checks the merged source, builds the packages, creates its `vX.Y.Z` tag and publishes the completed release. No manual tag command or second approval is needed. Ordinary code PRs do not publish.

## Downloads

| Package | Contents | Use |
| --- | --- | --- |
| `eu4-harmony-<version>-windows-x64.zip` | `version.dll`, `eu4-harmony/eu4_harmony_core.dll`, `eu4-harmony/eu4_harmony_crash_dumps.dll`, `eu4-harmony/fonts/*.ttf` | Extract into the game folder beside `eu4.exe` with the game closed |
| `eu4-harmony-cli-<version>-windows-x64.zip` | `eu4-harmony.exe` | Extract wherever the command line tool is run; it finds the game through Steam or `EU4_GAME_DIR` |

The packages contain no development settings, debug symbols or checksum file. Both come from the same optimized player build. The CLI is optional for players. GitHub also provides its usual source archives.

A framework installed from the ZIP is updated by downloading and extracting a newer ZIP. The local core takes precedence over the Workshop core; Steam does not update that local copy. Remove `eu4_harmony_core.dll`, `eu4_harmony_crash_dumps.dll` and `fonts/` from the game folder's `eu4-harmony/` directory to use the subscribed Workshop core again. See the [installation instructions](../README.md#installing).

## Publishing a version

Raise `workspace.package.version` in `Cargo.toml` (and optionally set `[workspace.metadata.harmony].codename` to a major-version city codename such as `"Constantinople"`), update every internal package version in `Cargo.lock`, add a nonempty `## X.Y.Z` section to `CHANGELOG.md`, and — for every release after `1.0.1` — prepend the new release entry to `core/release_notes.json`'s newest-first `releases` list (keeping recent releases) with player-facing highlights in all 8 framework UI languages (`english`, `french`, `german`, `spanish`, `simp_chinese`, `trad_chinese`, `japanese`, `korean`). Always keep a canonical three-part stable version (`X.Y.Z`, for example `1.0.0`) on `master` — never commit prerelease suffixes into `master` or publish GitHub Pre-releases.

Patch fixes for the current minor release (`X.Y.Z+1`) land on `master` so urgent fixes can ship without waiting on next-minor work. Next-minor work may be staged on a `release/X.Y.0` branch so rolling changes can soak on the Steam Workshop Beta channel (`--channel beta --allow-branch`) without blocking patch releases on `master`; smaller changes can also be tested directly from `master` commits (`--channel beta`). `release/*` branches are protected by the repository ruleset (pull requests only, required `ci` check, and no force-pushing so concurrent branches stay valid, while allowing branch deletion after merge). `cargo xtask release` embeds the 8-character Git commit hash into `core.log`, `report.txt`, and the About page so every beta build stays uniquely traceable without altering `Cargo.toml` or slowing down incremental development builds. Once a beta build is verified, merge any intervening `master` hotfixes into the release branch (if used), bump the version, and merge the `X.Y.Z` version PR into `master` to publish the GitHub Release and upload the public Workshop channel. The same changelog section supplies the GitHub notes and public Workshop change note (converted to BBCode with real newlines), `core/release_notes.json` drives the one-time main-menu update modal and About-page button, and the optional codename appears in the GitHub Release title, in-game corner bar and About page, and framework logs.

Complete the local game-dependent checks appropriate to the runtime changes and merge the version PR. That merge is the release approval. The Release workflow compares the workspace version before and after the merge. It publishes an increase, skips an unchanged version and refuses a lowered or malformed version.

### Writing release notes

Both `CHANGELOG.md` and `core/release_notes.json` are read directly by players:

- **Describe player impact in plain language**: explain what changed for the player and avoid internal engineering jargon (implementation mechanisms, internal subsystem names, or low-level rendering terms). Keep `CHANGELOG.md` free of external URLs so public Steam Workshop change notes do not trigger extra content moderation.
- **Distinguish base-game bug fixes from Harmony bug fixes, using a consistent symptom-first form**:
  - **Base-game (vanilla EU4) bug fixes**:
    - **English**: `Fixed a base-game issue where <complete clause describing the previous symptom>.`
    - **Chinese**: `修复了游戏本体的一个问题，曾导致……` (Simplified) and `修復了遊戲本體的一個問題，曾導致……` (Traditional).
  - **Harmony bug fixes**:
    - **English**: `Fixed an issue where <complete clause describing the previous symptom>.`
    - **Chinese**: `修复了一个问题，曾导致……` (Simplified) and `修復了一個問題，曾導致……` (Traditional).
  - Use past tense or `could` / `would` after `where` in English, keep corner brackets (`「」`, `『』`) in Chinese, and follow the same natural base-game vs. Harmony distinction in the other UI languages (`french`, `german`, `spanish`, `japanese`, `korean`). In `CHANGELOG.md`, group sections with bold headings (`**New features & improvements**`, `**Base-game fixes**`, `**Harmony fixes**`, `**For mod authors**`) rather than `###` so the Steam Workshop BBCode conversion renders cleanly.

### Manual pre-release checklist

Automated `cargo xtask scenario release` runs hidden, muted, and unattended. Before publishing a release with relevant runtime changes, spot-check only the desktop-dependent items that automation cannot observe:

- **Audio perception**: launch visibly with sound (`cargo xtask game start --visible --sound --owner <name>`) and confirm music loudness normalization, leveling, and volume sliders sound clean without clipping or silence.
- **Window & desktop transitions**: minimize/restore and Alt-Tab in borderless and fullscreen modes (plus multi-monitor DPI changes when available) to confirm Direct3D9 recovery, cursor confinement, and Framework UI sharpness.
- **Visual CJK & Workshop spot-check**: glance at live CJK typography (body, headings, map names, edit boxes) and rendered Steam Workshop cover/showcase slides.

The workflow then requires:

- matching workspace and internal lockfile versions, and a nonempty change note;
- the selected source already merged into master;
- the existing CI checks for that exact source;
- a successful optimized player build and exact package validation.

After those checks it creates the annotated version tag at the selected commit, uploads and checks both ZIPs in a draft, and makes the release public. An existing tag must select exactly the same commit; the workflow never moves it. Master advancing while the job runs does not change the selected source.

The tag and Release are created in the same workflow. A tag created with GitHub's normal workflow token does not trigger another push workflow. Only the publication job has contents-write permission; no personal token, Steam credentials or self-hosted runner is required.

CI runs formatting, builds, tests and all clippy configurations. It does not have EU4 and cannot perform offline dependency-point checks or running-game scenarios. The actual packages use the optimized `player` profile, separate from CI's unoptimized release-profile checks. GitHub packaging needs neither the game nor Steam.

## Optional preparation

A manual preparation run on master checks the configuration, source and packages without creating a tag or publishing:

```bash
gh workflow run release.yml --ref master
```

This is optional and is not a step maintainers must perform for every version. Its Actions artifacts are preparation results, not a GitHub Release. Normal publication starts by merging the version PR.

## Failures and retries

Rerun a failed workflow for the same unchanged source. An existing matching tag is reused and a matching draft can have partial attachments repaired before publication. A newer version does not cancel a publication in progress; attempts for the same selected source are serialized.

An already public matching release is complete and its attachments are not overwritten. A conflicting source, tag or missing expected public attachment fails rather than silently repairing a version players may already have downloaded. A delayed older version must not replace a newer version as the latest release.

Do not move a version tag. A fix to source used for publication, including workflow code, needs a new version PR. Changes that keep the workspace version unchanged do not request another publication. Version 0.2.0 remains on its original tag and was published by the earlier tag-triggered workflow.

## Local commands and Workshop upload

`cargo xtask release-check --out target/dist` checks clean source merged into master and writes internal `release.json` metadata. It does not need the tag yet. Add `--tag vX.Y.Z` when checking an existing local and remote tag at HEAD. This metadata is passed between workflow jobs and is not a Release attachment.

`cargo xtask release` creates the two ZIPs in `target/dist`, preserving that metadata, and also packs `target/workshop/harmony` (or `target/workshop/harmony-beta` with `--channel beta`). Use `--out <folder>` for another package folder or `--no-workshop` to skip the Workshop item. Every archive is checked for its exact file set and bytes against the player build.

Workshop upload is independent of GitHub publication. For the public channel, from a clean checkout of the automatically created version tag, build the media covers, pack the item and upload locally through the signed-in desktop Steam client:

```bash
python workshop/media/build.py
cargo xtask release
cargo xtask workshop-upload
```

For the beta channel (`beta_published_file_id` in `workshop/item.toml`), no version tag is required: pack and upload any clean commit merged into `origin/master`, or any clean commit on a `release/X.Y.0` staging branch with `--allow-branch`, optionally passing `--note "..."`:

```bash
python workshop/media/build.py
cargo xtask release --channel beta
cargo xtask workshop-upload --channel beta            # from origin/master
cargo xtask workshop-upload --channel beta --allow-branch  # from release/X.Y.0
```

Authentication reuses the running desktop Steam client via EU4's `steam_api64.dll` (`ISteamUGC` v016) without displacing the desktop session. Pass `--sync-page` alongside `workshop-upload`, or run `cargo xtask workshop-sync-page [--channel beta]` independently, to sync all 5 localized titles (`workshop/item.toml` `[titles]`), BBCode descriptions, tags, cover image and 5 showcase slides without touching visibility. Use `cargo xtask workshop-status [--channel beta]` for a read-only check of the signed-in account and live item metadata. Public uploads require the existing local and remote tag to select HEAD, that commit merged into master, and the packed stamp, version, channel and item id to match. A detached checkout is supported. Upload never creates or moves a tag. Initial creation of a channel's Workshop item uses `--create` (with `--channel public` or `--channel beta`) and records its id in `workshop/item.toml`; see [development tools](dev-tools.md#the-first-upload).

## Synchronized major-release trio launch

Harmony (`eu4-harmony`) and its two first-party companion extensions ([eu4-regional-combat](https://github.com/KisinTheFlame/eu4-regional-combat) and [eu4-convenience-tools](https://github.com/KisinTheFlame/eu4-convenience-tools)) each maintain an existing beta Workshop item and defer creation of their new public Workshop items until launch day so all three enter Steam's newly-published discovery window together with zero broken cross-links.

1. **Create the three private public items on launch day** (do not flip visibility to Public yet):
   - In `eu4-harmony`: run `python workshop/media/build.py`, `cargo xtask release`, and `cargo xtask workshop-upload --create` to obtain Harmony's new public `published_file_id`.
   - In `eu4-regional-combat` and `eu4-convenience-tools`: run `.\workshop\upload.ps1 -Channel public -Create` in each repository (private by default) to create their public items through `eu4-harmony workshop` and record their new `published_file_id` values in `workshop/workshop.toml` and `workshop/item.toml`.
2. **Backfill all three public IDs and bump Harmony's version**:
   - In `eu4-harmony`: set `workspace.package.version = "1.0.0"`, `[workspace.metadata.harmony].codename = "Constantinople"` in `Cargo.toml`, update `Cargo.lock` and `CHANGELOG.md`, update `published_file_id` and `[featured_mods]` in `workshop/item.toml`, and update the Workshop IDs in `README*.md` and `workshop/description.*.bbcode`. Merge the version PR so GitHub publishes the `v1.0.0` tag and ZIPs.
   - In `eu4-regional-combat` and `eu4-convenience-tools`: record the new `published_file_id`, `required_public_item` (and `required_items` in `[channels.public]` of `workshop/workshop.toml`), and companion mod ID in `workshop/item.toml`, update `workshop/description.*.bbcode` and `README*.md`, and update `minimum_harmony_version` if needed.
3. **Upload the final public packages and sync all pages with baked IDs**:
   - In `eu4-harmony`: from a clean checkout of `v1.0.0`, rebuild media (`python workshop/media/build.py`), run `cargo xtask release`, and run `cargo xtask workshop-upload --sync-page` so `version.dll` ships with both the new public ID and the beta ID whitelisted and all 5 localized titles, BBCode descriptions, tags and showcase slides are synced automatically.
   - In both companion repositories: run `.\workshop\upload.ps1 -Channel public -SyncPage -Note "Initial public release for Harmony 1.0.0"` (which rebuilds showcase media, checks/packages `mod/`, stamps the public `descriptor.mod`, and uploads content alongside all 5 localized titles/descriptions, 3 showcase slides, tags, and Harmony's required item ID via `eu4-harmony workshop`).
4. **Create the official collection while still Private**:
   - Create an official **EU4 Harmony Collection** containing all three public items so players can subscribe in one click.
5. **Flip all three items and the Collection to Public together** (using `--visibility public` on `cargo xtask workshop-sync-page` and `eu4-harmony workshop sync-page`), then update the three older Beta items' top notices pointing players to the new public releases (`cargo xtask workshop-sync-page --channel beta` and `eu4-harmony workshop sync-page --config workshop\workshop.toml --channel beta`).
