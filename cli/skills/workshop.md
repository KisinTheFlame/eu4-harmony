workshop: publishing a mod to the Steam Workshop

eu4-harmony workshop uploads any clean EU4 mod folder (containing
descriptor.mod) through EU4's steam_api64.dll and the running desktop Steam
client. Desktop Steam stays signed in: no password prompt, no Steam Guard
code and no SteamCMD.

prerequisites:

- The desktop Steam client is running and signed in to an account that owns
  EU4 and has owner or contributor permission on the target Workshop item.
- EU4 is installed (found via --game-dir, EU4_GAME_DIR or Steam).
- The upload folder is clean: no .git/, .eu4-harmony/, eu4-harmony/tests/,
  and no local path=/archive= in descriptor.mod (run eu4-harmony package
  first for Harmony mods).

zero-config upload (descriptor.mod only):

1. First creation (private by default):
     eu4-harmony workshop upload <packaged dir> --create --note "Initial release"
   Records remote_file_id="<id>" in <packaged dir>/descriptor.mod immediately.
   Copy that remote_file_id into your source descriptor.mod too if you repack.
2. Subsequent updates (leaves page titles, descriptions, slides, tags and
   visibility untouched):
     eu4-harmony workshop upload <packaged dir> --note "Fixes ..."
3. Inspect the live item without changing anything:
     eu4-harmony workshop status <packaged dir>

declarative workshop.toml (localized pages, slides, required items, channels):

Create a workshop.toml (paths inside are relative to workshop.toml). Only
explicitly declared fields are synced; omitted fields are never touched on
Steam:

  published_file_id = 0          # or per-channel under [channels.<name>]
  content = "dist/my-mod"
  cover = "media/thumbnail.png"
  tags = ["Gameplay", "Utilities"]
  required_items = [3837775887]  # e.g. Harmony's Workshop item id
  slides = ["media/01.png", "media/02.png"]

  [titles]
  english = "My Mod"
  schinese = "我的 Mod"

  [descriptions]
  english = "workshop/description.english.bbcode"
  schinese = "workshop/description.schinese.bbcode"

  [channels.beta]
  published_file_id = 0
  cover = "media/thumbnail-beta.png"
  title_suffix = " (Beta)"

common commands with workshop.toml:

- Create a private item and write its id back into workshop.toml:
    eu4-harmony workshop upload --config workshop.toml [--channel beta] --create --sync-page
- Upload new mod files only:
    eu4-harmony workshop upload --config workshop.toml [--channel beta] --note "v1.1.0"
- Sync page text, cover, showcase slides, tags and required items without
  re-uploading mod files:
    eu4-harmony workshop sync-page --config workshop.toml [--channel beta]
- Change visibility explicitly (public, friends, private, unlisted):
    eu4-harmony workshop sync-page --config workshop.toml --visibility public
- Inspect live metadata (owner, titles, visibility, tags, required items,
  timestamps and additional previews):
    eu4-harmony workshop status --config workshop.toml [--channel beta]
