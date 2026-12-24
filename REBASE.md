# Rebasing LaunchBay Violet onto a new upstream VioletOS release

The fork is one branch and one diff. To reapply it:

1. Fetch the new upstream release and note its commit.
2. From the fork tree: `git diff 2c13a5b27a5038874d58c00db0a388712bdd1a63..launchbay-violet > fork.patch`
   (2c13a5b is the current base pin; update FORK-CHANGES.md when it moves).
3. Check out the new upstream commit on a fresh branch `launchbay-violet`,
   then apply in this order (fewest conflicts first):
   - New files, verbatim unless noted: `apps/open/store/src/fleet.rs`,
     `test-apps/lbtest/**`, `FORK-CHANGES.md`, `REBASE.md`.
   - `apps/open/store/src/main.rs`: reapply the marked
     "(LaunchBay Violet fork)" hunks — module line, `Target::FleetRow/FleetKey`,
     Store fleet fields + `FleetLoad`, the fleet methods block
     (`start_fleet_fetch` … `fleet_tap`), the `poll_worker` fleet drain and
     InstallDone logging, `enter()`'s `start_fleet_fetch()`, `rows()` /
     `fleet_rows()` accounting, the `hit()` fleet branch, the `tap()` fleet
     arms, `draw_fleet_rows` + its call in `draw_rows`, and the manual
     sheet caption.
4. Re-check, in this order:
   - `github.rs` helper signatures the fork calls:
     `install_from_github`, `update_from_github`, `uninstall_app`,
     `spawn_uninstall`, `normalize_repo`, the `json` parser
     (`parse`, `Val::get/as_str/as_arr`), `WorkerMsg`, `InstallOutcome`,
     `InstallStage`, and `versions::load_receipt` (+ `Receipt.version`
     still being the installed-from tag).
   - `main.rs` view structure: the plain (non-Studio) list still flows
     through `rows()` / `row_top()` / `hit()` / `draw_rows()` with one
     index space, and the sheet caption line still exists to relabel.
   - `manifest.txt`: the Store still carries `caps: net install-apps`.
   - The apps workspace still builds the Store with no new crates
     (`fleet.rs` uses only `std`, `violet`, and the stock `github` module).
5. Rebuild and re-verify: store host tests
   (`cargo test -p store --profile host-test` in `apps/`), `make qemu-image`,
   and `make test-integration` (baseline 705 passed / 0 failed, both page
   variants), then the emulator fleet scenarios (install, update, remove,
   catalog-down, wrong-pin refusal).
6. Update the base pin in FORK-CHANGES.md to the new upstream commit.
