# LaunchBay Violet

A custom VioletOS image whose built-in Store is curated from the fleet
catalog (`violetApps`) instead of the public GitHub topic search.

The Store is a minimal, clearly-diffed fork of the stock VioletOS Store
(`apps/open/store`), based on upstream VioletOS commit
`2c13a5b27a5038874d58c00db0a388712bdd1a63`. The fork changes presentation
and catalog source only — all install machinery (digest verification,
consent prompts, receipts, update/remove) is stock. See
[FORK-CHANGES.md](FORK-CHANGES.md) for the exact diff and
[REBASE.md](REBASE.md) for how the fork is reapplied onto new upstream
releases.

## Contents

- `apps/open/store/src/` — the forked Store source (`main.rs` view changes
  plus the new `fleet.rs` catalog module).
- `violet-catalog.json` — the phone-facing catalog (violetApps-only public
  extract; the phone fetches it unauthenticated). The fleet catalog in the
  private MuseAI-Projects repo remains the source of truth.
- `test-apps/lbtest/` — the lbtest fixture app used by the emulator test
  scenarios (also published standalone as `agoura/violet-test-app`).
- `test/` — test catalog variants used by the Phase 3 emulator scenarios.

## Building the image

Drop `apps/open/store` into a VioletOS tree at the pinned base commit,
then build the QEMU image on a Linux host with the Android NDK available:

```sh
export ANDROID_NDK_HOME=/opt/android-ndk/28.2.13676358
make qemu-image
```

The resulting image carries the forked Store at `/apps/store` in the boot
image, which is what gives it full install / update / remove authority.
Release v1.0.0 ships the built image artifacts; the image is
developer-signed, and flashing it to a handset happens on delivery day.
