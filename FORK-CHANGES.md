# LaunchBay Violet — fork changes

Base: VioletOS upstream commit `2c13a5b27a5038874d58c00db0a388712bdd1a63`
Branch: `launchbay-violet` — `git diff 2c13a5b..HEAD` is the whole fork patch set.

LaunchBay Violet is a fork of the stock Store (`apps/open/store`) that leads
with our own fleet catalog. Presentation and catalog source, plus — since
v1.0.1 — one deliberate routing change so the catalog tag binds which
release installs (see the v1.0.1 section below). The stock install
machinery itself is reused untouched (see the machinery statement below).

## v1.0.1 — the catalog tag is binding (fork machinery change, with reason)

In v1.0.0 the fleet install/update verified the catalog tag's asset
digest (`check_pin`) but then installed through the stock
newest-release selection (`install_from_github` / `update_from_github`
with `selected: None`): whatever release was newest in the repo is what
landed. Installing from the v1.0.0 test catalog landed v1.0.1, the row
then read "Update to 1.0.0 available" forever, and no true version-step
fleet update (older installed, newer pending) could ever be staged.
The catalog pin was exact for integrity but advisory for *which binary
lands* — wrong for a curated store, whose whole point is that the
catalog decides the version.

The fix is deliberately minimal and stays inside `fleet.rs`:
`spawn_fleet_install` still runs `check_pin` first, then fetches the
repo's versions through the stock `versions::fetch_versions` and picks
the one the catalog tags with the new pure function
`select_catalog_version` — matching on the tag, never on list position
(`fetch_versions` returns newest first). The selected release must
carry the asset the catalog names, and that asset's published digest
must equal the catalog pin; a missing tag, a different asset, or a
digest mismatch refuses the install with a named error before any
download. The install itself then goes through the stock version-pinned
entry point `github::spawn_version_install` (the same `selected:
Version` path the stock versions browser uses), which re-resolves the
tag's commit at install time and refuses if the tag has moved.
`github.rs` and `github/versions.rs` are still untouched; the stock
machinery is reused, only the fleet routing into it changed. Covered by
the host test
`catalog_selection_picks_the_catalog_tag_not_the_newest_release`
(catalog tag v1.0.0 selected over a newer v1.0.1 listed first; wrong
pin and unknown tag both refuse).

One protection had to be re-stated on the fleet side, also found by
this fix's emulator pass: on the unpinned path, the never-downgrade
rule lives inside `select_release_asset`'s scan (it stops at the
installed release's position in the release list). The pinned path
bypasses that scan, and the first v1.0.1 build therefore *downgraded*
an installed 1.0.1 to the catalog's 1.0.0 where v1.0.0 had kept 1.0.1 —
the P-3 scenario caught it before ship. `fleet.rs` now applies the
same floor in the same terms (`check_no_downgrade`): on an update, the
catalog tag must sit at or above the installed tag (from the Store's
own receipt, repo-matched) in the fetched release list, or the update
refuses with the installed version kept; an installed tag absent from
the list sets no floor, exactly as in stock. Covered by the host test
`pinned_updates_never_downgrade_below_the_installed_release` and by
the re-run P-3 emulator scenario.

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
- `spawn_fleet_install`: pin check first, then (v1.0.1) the stock
  version-pinned `github::spawn_version_install` with the `Version` the
  catalog tags — selected by `select_catalog_version` — and the package
  id pinned to the entry's slug. (In v1.0.0 this called the stock
  `github::install_from_github` / `github::update_from_github` newest-
  release selection instead; see the v1.0.1 section for why that was
  wrong.)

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
`spawn_uninstall` entry points — and, since v1.0.1, the stock
version-pinned `spawn_version_install` entry point for fleet
installs/updates. The only machinery-adjacent code is in `fleet.rs`:
the pin pre-flight and the catalog-version selection, both justified
above.
