# LaunchBay Violet — fork changes

Base: VioletOS upstream commit `2c13a5b27a5038874d58c00db0a388712bdd1a63`
Branch: `launchbay-violet` — `git diff 2c13a5b..HEAD` is the whole fork patch set.

LaunchBay Violet is a fork of the stock Store (`apps/open/store`) that leads
with our own fleet catalog. Presentation and catalog source only; the stock
install machinery is reused untouched (see the machinery statement below).

## Why a public catalog copy exists

The fleet catalog's source of truth lives in the private MuseAI-Projects
repo (`fleet-catalog.json`, `violetApps` section). The phone fetches its
catalog unauthenticated, so it cannot read that repo. The phone-facing
catalog is therefore a public extract of the `violetApps` section alone,
published at the catalog URL below. Nothing else from the private repo is
in it.

## Changes

### New file: `apps/open/store/src/fleet.rs`
- Catalog source: fetches the phone-facing catalog JSON from the URL set at
  build time by the environment variable `LAUNCHBAY_CATALOG_URL`
  (`option_env!`), defaulting to
  `https://raw.githubusercontent.com/agoura/launchbay-violet/main/violet-catalog.json`.
  Shape: `{"version":2,"violetApps":[{slug,name,repo,version,tag,kind,asset,sha256,line,caps}]}`,
  parsed with the stock `github::json` parser (no new crates).
- Validation: an entry with missing/invalid fields, a bad slug, or a bad
  sha256 format is skipped, the rest of the list is kept, and each skip is
  logged as `store: fleet skip <slug-or-index> (<reason>)`.
- Kind gate (Phase 3 fix): only kinds the stock install machinery can
  install as an app (`elf`, `vbdl`, `python`) are installable. Any other
  kind — notably `image`, the kind of the production fleet entry for
  LaunchBay Violet itself (asset `qemu64.bin`, an OS image) — is skipped
  at parse time with `store: fleet skip <slug> (kind <kind> not
  installable)`, so the Store never offers Install/Update for an OS
  image. Covered by the host test
  `non_installable_kinds_are_skipped_and_installable_kinds_kept`.
- State in words: `state_of` computes `Not installed` /
  `Installed <version>` / `Update to <version> available` from the installed
  list plus the Store's own receipt for the slug (`versions::load_receipt`),
  comparing the receipt's version (the tag it was installed from) with the
  catalog tag, normalising a leading `v`.
- Catalog-pin second check: `check_pin` runs before any catalog install or
  update. It fetches the repo's releases from the GitHub API, finds the
  asset the catalog entry names (in the release the catalog tags, else the
  first non-draft release carrying it), and compares its published digest
  against the entry's pinned sha256. Mismatch, a missing digest, or a
  missing asset refuses the install with a named error
  (`Catalog pin check failed for <slug>: …`), logged and shown in the UI.
  Placement note: `github.rs`'s own release picker
  (`pick_release_asset`) is `#[cfg(test)]`-only and its live selection path
  is private inside `install_or_update_from_github`, so the check cannot
  reuse it without machinery changes; the fork-side pre-flight in
  `fleet.rs` reuses the stock JSON parser and the stock install entry
  points instead, duplicating only release-asset lookup by exact name.
- `spawn_fleet_install`: pin check first, then the stock
  `github::install_from_github` / `github::update_from_github` with the
  package id pinned to the entry's slug.

### Changed: `apps/open/store/src/main.rs`
- `mod fleet;` and the Store's fleet state (entries, load state, per-entry
  state words, fetch channel, in-flight fleet actions).
- The home/discovery list (plain faceplate view, Top kind, no search)
  leads with an "Our apps" section: a heading row, then one row per
  catalog entry showing its name, its `line`, and its state in words, with
  a word key on the row — Install when not installed, Update when an
  update is available, Remove when installed and current (the row body
  opens an installed app). Rows are the first rows of the stock list, so
  stock rows, search, kinds, pages and the sheet keep their stock
  behaviour below/after them. In Studio view the section is not drawn
  (stock Studio layout untouched; see v1.1 items).
- Catalog fetch/parse failure: the section shows
  "Catalog unavailable — check the connection. Installed apps are
  unaffected." and the rest of the Store keeps working; the failure is
  logged (`store: fleet catalog error (…)`) and the fetch is retried when
  the Store next comes to the front.
- Logging, in the stock `store:` println style:
  `store: fleet catalog loaded (<n> apps)`, `store: fleet catalog error (…)`,
  `store: fleet state <slug> <state words>` (on change),
  `store: fleet skip …`, `store: fleet pin refused <slug> (…)`, and
  `store: fleet <install|update|remove> started|finished|failed <slug>`.
- The manual sheet's field caption is relabelled from "GitHub" to
  "Manual install — GitHub repository (owner/repo)". The stock manual
  owner/repo install box itself is unchanged.

### New: `test-apps/lbtest/` (fixture, not in `apps/open`)
A minimal Violet open app (standalone crate, path dependency on
`apps/lib/violet`, modelled on `calculator`'s skeleton): displays its
version, writes a marker file with its version to `/data/lbtest.marker`
on launch, and logs `lbtest: version <v> marker <m>`. Its version is a
const in `src/main.rs`; the v1.0.0 and v1.0.1 fixture ELFs differ only in
that const.

### New: `FORK-CHANGES.md`, `REBASE.md` (this file and its companion)

## Modes (Off / Notify / Auto-on-open)

The stock Store has no settings surface of its own to extend (its only
settings are the shared faceplate look settings, which are appearance,
not Store behaviour). Per the fork rule — do not invent a settings
system — v1.0 ships **Notify-by-default**: the catalog is checked when
the Store opens, states are shown in words, and nothing installs or
updates without a tap. **v1.1 item:** add Off / Notify / Auto-on-open
modes if and when the Store gains a settings surface (or Andrew approves
a minimal one); Auto-on-open must reuse the same pin check and receipts.

## Machinery statement

No changes to `github.rs`, `github/versions.rs`, `catalogue.rs`,
`studio.rs`, or `motion.rs`. `verify_asset`, `verify_elf`, VBDL
streaming, consent prompts, receipts, never-downgrade, and
`begin/save_receipt` are reused exactly as stock, through the public
`install_from_github` / `update_from_github` / `uninstall_app` /
`spawn_uninstall` entry points. The only machinery-adjacent code is the
fork-side pin pre-flight in `fleet.rs`, justified above.
