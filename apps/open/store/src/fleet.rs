//! LaunchBay Violet fork: the fleet catalog ("Our apps").
//!
//! Fetches the phone-facing catalog JSON (an extract of fleet-catalog.json's
//! `violetApps` section, published as a public copy because the source repo
//! MuseAI-Projects is private and the phone fetches unauthenticated) from
//! the URL set at build time by `LAUNCHBAY_CATALOG_URL`, validates each
//! entry, computes each entry's state in words from the installed list and
//! the Store's own receipt, and — before any catalog install/update —
//! checks the candidate release asset's published GitHub digest against
//! the catalog entry's pinned sha256, refusing on mismatch.
//!
//! Stock machinery (verify_asset, verify_elf, VBDL streaming, consent,
//! receipts, never-downgrade) is reused untouched. Since v1.0.1 the fleet
//! install/update goes through the stock version-pinned path
//! (`github::spawn_version_install` with the `Version` the catalog tags),
//! so the catalog tag is binding: exactly the tagged release installs,
//! never the repo's newest (see `select_catalog_version`).

use std::sync::mpsc::Sender;

use crate::github::{self, json};

/// The public phone-facing catalog, unless `LAUNCHBAY_CATALOG_URL` was set
/// when the Store was built.
pub fn catalog_url() -> &'static str {
    option_env!("LAUNCHBAY_CATALOG_URL")
        .unwrap_or("https://raw.githubusercontent.com/agoura/launchbay-violet/main/violet-catalog.json")
}

/// One validated entry of the catalog's `violetApps` list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FleetApp {
    pub slug: String,
    pub name: String,
    pub repo: String,
    pub version: String,
    pub tag: String,
    pub kind: String,
    pub asset: String,
    pub sha256: String,
    pub line: String,
    pub caps: Vec<String>,
}

/// An entry's state, in the words the row shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FleetState {
    NotInstalled,
    Installed(String),
    UpdateAvailable { installed: String, available: String },
}

impl FleetState {
    pub fn words(&self) -> String {
        match self {
            FleetState::NotInstalled => "Not installed".to_string(),
            FleetState::Installed(v) => format!("Installed {v}"),
            FleetState::UpdateAvailable { available, .. } => format!("Update to {available} available"),
        }
    }
}

fn valid_slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 12
        && !matches!(s, "python" | "agent" | "home" | "store" | "settings")
        && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
}

fn valid_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn valid_tag(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && !s.chars().any(|c| c.is_control() || c.is_whitespace())
        && s.split('/').all(|p| !p.is_empty() && p != "." && p != "..")
}

fn norm_tag(s: &str) -> &str {
    s.strip_prefix('v').unwrap_or(s)
}

/// Parse the catalog JSON. A malformed entry is skipped (and logged as
/// `store: fleet skip <slug-or-index> (<reason>)`); the rest of the list
/// is kept. A malformed document is an error.
pub fn parse_catalog(bytes: &[u8]) -> Result<Vec<FleetApp>, String> {
    let root = json::parse(bytes).map_err(|_| "Malformed catalog JSON".to_string())?;
    let list = root
        .get("violetApps")
        .and_then(json::Val::as_arr)
        .ok_or("Catalog has no violetApps list")?;
    let mut out = Vec::new();
    for (i, item) in list.iter().enumerate() {
        match parse_entry(item) {
            Ok(app) => out.push(app),
            Err((slug, reason)) => {
                let who = slug.unwrap_or_else(|| i.to_string());
                println!("store: fleet skip {who} ({reason})");
            }
        }
    }
    Ok(out)
}

fn parse_entry(item: &json::Val) -> Result<FleetApp, (Option<String>, String)> {
    let slug_hint = item.get("slug").and_then(json::Val::as_str).map(str::to_string);
    let bad = |reason: &str| Err((slug_hint.clone(), reason.to_string()));
    let field = |key: &str| item.get(key).and_then(json::Val::as_str).map(str::to_string);
    let Some(slug) = field("slug") else { return bad("missing slug") };
    if !valid_slug(&slug) {
        return bad("bad slug");
    }
    let Some(name) = field("name").filter(|s| !s.trim().is_empty()) else { return bad("missing name") };
    let Some(repo_raw) = field("repo") else { return bad("missing repo") };
    let Some(repo) = github::normalize_repo(&repo_raw) else { return bad("bad repo") };
    let Some(version) = field("version").filter(|s| !s.trim().is_empty()) else { return bad("missing version") };
    let Some(tag) = field("tag") else { return bad("missing tag") };
    if !valid_tag(&tag) {
        return bad("bad tag");
    }
    let Some(kind) = field("kind").filter(|s| !s.trim().is_empty()) else { return bad("missing kind") };
    // Only kinds the stock install machinery can install as an app are
    // installable. Anything else (notably kind "image", an OS image such
    // as LaunchBay Violet itself, asset qemu64.bin) must never be offered
    // an Install/Update action, so the entry is skipped here.
    if !matches!(kind.as_str(), "elf" | "vbdl" | "python") {
        return Err((slug_hint.clone(), format!("kind {kind} not installable")));
    }
    let Some(asset) = field("asset").filter(|s| !s.trim().is_empty()) else { return bad("missing asset") };
    let Some(sha256) = field("sha256") else { return bad("missing sha256") };
    if !valid_sha256(&sha256) {
        return bad("bad sha256 format");
    }
    let Some(line) = field("line") else { return bad("missing line") };
    let Some(caps_val) = item.get("caps") else { return bad("missing caps") };
    let Some(caps_arr) = caps_val.as_arr() else { return bad("bad caps") };
    let mut caps = Vec::new();
    for c in caps_arr {
        let Some(c) = c.as_str() else { return bad("bad caps entry") };
        caps.push(c.to_string());
    }
    Ok(FleetApp { slug, name, repo, version, tag, kind, asset, sha256, line, caps })
}

/// An entry's state from whether its slug is installed and the Store's own
/// receipt for it: the receipt's version is the tag it was installed from,
/// compared with the catalog tag with a leading "v" normalised away.
pub fn state_of(app: &FleetApp, installed: bool, receipt_version: Option<&str>) -> FleetState {
    if !installed {
        return FleetState::NotInstalled;
    }
    match receipt_version {
        Some(have) if norm_tag(have) != norm_tag(&app.tag) => FleetState::UpdateAvailable {
            installed: have.to_string(),
            available: app.version.clone(),
        },
        Some(_) => FleetState::Installed(app.version.clone()),
        None => FleetState::Installed(app.version.clone()),
    }
}

/// Fetch and parse the fleet catalog.
pub fn fetch_catalog() -> Result<Vec<FleetApp>, String> {
    let resp = violet::http::get(catalog_url(), &[("User-Agent", "VioletOS")])
        .map_err(|e| format!("Network error: {e}"))?;
    if resp.status != 200 {
        return Err(format!("Catalog returned HTTP {}", resp.status));
    }
    parse_catalog(&resp.body)
}

pub enum FleetMsg {
    Loaded(Result<Vec<FleetApp>, String>),
}

pub fn spawn_fetch(tx: Sender<FleetMsg>) {
    std::thread::spawn(move || {
        let _ = tx.send(FleetMsg::Loaded(fetch_catalog()));
    });
}

/// The catalog-pin second check: the published GitHub digest of the asset
/// the catalog names, in the release the catalog tags (or, failing that,
/// the first non-draft release carrying that asset), must equal the
/// catalog entry's pinned sha256. Any doubt refuses the install.
pub fn check_pin(app: &FleetApp) -> Result<(), String> {
    let refuse = |reason: String| -> String {
        format!("Catalog pin check failed for {}: {reason}", app.slug)
    };
    let url = format!("https://api.github.com/repos/{}/releases?per_page=8", app.repo);
    let resp = violet::http::get(&url, &[("User-Agent", "VioletOS"), ("Accept", "application/vnd.github+json")])
        .map_err(|e| refuse(format!("Network error: {e}")))?;
    if resp.status != 200 {
        return Err(refuse(format!("GitHub returned HTTP {}", resp.status)));
    }
    let root = json::parse(&resp.body).map_err(|_| refuse("Malformed GitHub response".into()))?;
    let Some(releases) = root.as_arr() else {
        return Err(refuse("Malformed GitHub response".into()));
    };
    let digest_of = |rel: &json::Val| -> Option<Option<String>> {
        let assets = rel.get("assets")?.as_arr()?;
        let asset = assets.iter().find(|a| a.get("name").and_then(json::Val::as_str) == Some(app.asset.as_str()))?;
        match asset.get("digest") {
            None | Some(json::Val::Null) => Some(None),
            Some(v) => Some(
                v.as_str()
                    .and_then(|d| d.strip_prefix("sha256:"))
                    .filter(|d| valid_sha256(d))
                    .map(str::to_string),
            ),
        }
    };
    let mut found: Option<Option<String>> = None;
    for rel in releases.iter().filter(|r| r.get("draft") != Some(&json::Val::Bool(true))) {
        if rel.get("tag_name").and_then(json::Val::as_str) == Some(app.tag.as_str()) {
            if let Some(d) = digest_of(rel) {
                found = Some(d);
                break;
            }
        }
    }
    if found.is_none() {
        for rel in releases.iter().filter(|r| r.get("draft") != Some(&json::Val::Bool(true))) {
            if let Some(d) = digest_of(rel) {
                found = Some(d);
                break;
            }
        }
    }
    match found {
        None => Err(refuse(format!("release asset {} not found", app.asset))),
        Some(None) => Err(refuse(format!("release asset {} has no published digest", app.asset))),
        Some(Some(digest)) if digest == app.sha256 => Ok(()),
        Some(Some(digest)) => Err(refuse(format!(
            "catalog pins {} but GitHub publishes {digest}",
            app.sha256
        ))),
    }
}

/// Choose the installable release the catalog entry pins, from the repo's
/// fetched versions. `fetch_versions` returns releases newest first, so
/// matching on the tag — never on position — is what makes the catalog
/// tag binding (the v1.0.1 fix; in v1.0.0 the fleet path installed through
/// the stock newest-release selection, so the pin was advisory and a
/// v1.0.0 catalog entry landed v1.0.1). The selected release must carry
/// the asset the catalog names, and that asset's published digest must
/// equal the catalog pin, so the bytes that land are the bytes the
/// catalog vouches for. Any doubt refuses.
pub fn select_catalog_version<'a>(
    versions: &'a [github::versions::Version],
    app: &FleetApp,
) -> Result<&'a github::versions::Version, String> {
    let version = versions
        .iter()
        .find(|v| v.tag == app.tag)
        .ok_or_else(|| format!("release {} not found in {}", app.tag, app.repo))?;
    if version.asset.name != app.asset {
        return Err(format!(
            "release {} carries {} but the catalog names {}",
            app.tag, version.asset.name, app.asset
        ));
    }
    match version.asset.digest.as_deref() {
        Some(digest) if digest == app.sha256 => Ok(version),
        Some(digest) => Err(format!(
            "catalog pins {} but release {} publishes {digest}",
            app.sha256, app.tag
        )),
        None => Err(format!(
            "release {} asset {} has no published digest",
            app.tag, app.asset
        )),
    }
}

/// The stock never-downgrade floor, mirrored for the pinned path. On the
/// unpinned path `select_release_asset` stops its scan at the installed
/// release's position in the release list (newest first), so an update
/// can never land an older release; the pinned path bypasses that scan,
/// so the floor is re-stated here in the same position terms: when
/// updating, the catalog tag must sit at or above the installed tag in
/// the fetched list. A catalog tag below the installed one refuses; the
/// installed version is kept. An installed tag absent from the list sets
/// no floor, exactly as in stock. (Caught by the v1.0.1 emulator
/// scenarios: without this guard the pinned path downgraded 1.0.1 to
/// 1.0.0 where v1.0.0's unpinned path had kept 1.0.1.)
pub fn check_no_downgrade(
    versions: &[github::versions::Version],
    app: &FleetApp,
    installed_tag: Option<&str>,
) -> Result<(), String> {
    let Some(installed_tag) = installed_tag else { return Ok(()) };
    let Some(installed_at) = versions.iter().position(|v| v.tag == installed_tag) else {
        return Ok(());
    };
    let Some(catalog_at) = versions.iter().position(|v| v.tag == app.tag) else {
        return Ok(()); // select_catalog_version reports the missing tag
    };
    if catalog_at > installed_at {
        return Err(format!(
            "Catalog version {} is older than the installed {}; the installed version is kept",
            app.tag, installed_tag
        ));
    }
    Ok(())
}

/// Install or update a catalog row: the pin check first, then the stock
/// version-pinned install of exactly the release the catalog tags.
pub fn spawn_fleet_install(
    tx: Sender<github::WorkerMsg>,
    key: String,
    app: FleetApp,
    update: bool,
) {
    std::thread::spawn(move || {
        let refuse = |tx: &Sender<github::WorkerMsg>, key: &str, message: String| {
            println!("store: fleet pin refused {} ({message})", app.slug);
            let _ = tx.send(github::WorkerMsg::InstallDone(github::InstallOutcome::Error {
                key: key.to_string(),
                message,
            }));
        };
        if let Err(message) = check_pin(&app) {
            refuse(&tx, &key, message);
            return;
        }
        let versions = match github::versions::fetch_versions(&app.repo, &app.slug) {
            Ok(versions) => versions,
            Err(e) => {
                let message = format!("Could not list releases of {}: {e}", app.repo);
                println!("store: fleet version fetch failed {} ({message})", app.slug);
                let _ = tx.send(github::WorkerMsg::InstallDone(github::InstallOutcome::Error {
                    key,
                    message,
                }));
                return;
            }
        };
        if update {
            // The installed tag from the Store's own receipt for this
            // slug, trusted only for this repo (the unpinned path applies
            // the same filter, and likewise ignores the "Source" /
            // "Release" pseudo-versions).
            let installed_tag = github::versions::load_receipt(&app.slug)
                .filter(|r| r.repo == app.repo && !matches!(r.version.as_str(), "Source" | "Release"))
                .map(|r| r.version);
            if let Err(message) = check_no_downgrade(&versions, &app, installed_tag.as_deref()) {
                println!("store: fleet downgrade refused {} ({message})", app.slug);
                let _ = tx.send(github::WorkerMsg::InstallDone(github::InstallOutcome::Error {
                    key: key.clone(),
                    message,
                }));
                return;
            }
        }
        let version = match select_catalog_version(&versions, &app) {
            Ok(version) => version.clone(),
            Err(reason) => {
                refuse(&tx, &key, format!("Catalog pin check failed for {}: {reason}", app.slug));
                return;
            }
        };
        github::spawn_version_install(tx, key, app.slug.clone(), app.name.clone(), update, version);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"{"version":2,"violetApps":[
        {"slug":"lbtest","name":"LB Test","repo":"agoura/lbtest","version":"1.0.1","tag":"v1.0.1","kind":"elf","asset":"lbtest-aarch64.elf","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","line":"Fixture.","caps":["net"]},
        {"slug":"Bad Slug!","name":"X","repo":"a/b","version":"1","tag":"v1","kind":"elf","asset":"x.elf","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","line":"x","caps":[]},
        {"slug":"nopin","name":"X","repo":"a/b","version":"1","tag":"v1","kind":"elf","asset":"x.elf","sha256":"zz","line":"x","caps":[]},
        {"slug":"norepo","name":"X","version":"1","tag":"v1","kind":"elf","asset":"x.elf","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","line":"x","caps":[]},
        {"slug":"lbviolet","name":"LaunchBay Violet","repo":"agoura/launchbay-violet","version":"1.0.0","tag":"v1.0.0","kind":"image","asset":"qemu64.bin","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","line":"The OS image itself.","caps":[]}
    ]}"#;

    #[test]
    fn parses_good_entries_and_skips_bad_ones() {
        let apps = parse_catalog(GOOD.as_bytes()).unwrap();
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].slug, "lbtest");
        assert_eq!(apps[0].repo, "agoura/lbtest");
        assert_eq!(apps[0].caps, ["net"]);
    }

    #[test]
    fn a_malformed_document_is_an_error() {
        assert!(parse_catalog(b"not json").is_err());
        assert!(parse_catalog(b"{}").is_err());
    }

    #[test]
    fn states_are_in_words_and_v_prefixes_normalise() {
        let apps = parse_catalog(GOOD.as_bytes()).unwrap();
        let app = &apps[0];
        assert_eq!(state_of(app, false, None).words(), "Not installed");
        assert_eq!(state_of(app, true, Some("v1.0.1")).words(), "Installed 1.0.1");
        assert_eq!(state_of(app, true, Some("1.0.0")).words(), "Update to 1.0.1 available");
        assert_eq!(state_of(app, true, None).words(), "Installed 1.0.1");
    }

    #[test]
    fn non_installable_kinds_are_skipped_and_installable_kinds_kept() {
        for (kind, kept) in [("elf", true), ("vbdl", true), ("python", true), ("image", false), ("app", false)] {
            let doc = format!(
                r#"{{"version":2,"violetApps":[{{"slug":"k{kind}","name":"X","repo":"a/b","version":"1","tag":"v1","kind":"{kind}","asset":"x.elf","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","line":"x","caps":[]}}]}}"#
            );
            let apps = parse_catalog(doc.as_bytes()).unwrap();
            assert_eq!(apps.len(), usize::from(kept), "kind {kind}");
        }
    }

    fn fleet_app(tag: &str, sha256: &str) -> FleetApp {
        FleetApp {
            slug: "lbtest".into(),
            name: "LB Test".into(),
            repo: "agoura/violet-test-app".into(),
            version: tag.strip_prefix('v').unwrap_or(tag).into(),
            tag: tag.into(),
            kind: "elf".into(),
            asset: "lbtest-aarch64.elf".into(),
            sha256: sha256.into(),
            line: "Fixture.".into(),
            caps: vec![],
        }
    }

    fn pinned_version(tag: &str, digest: &str) -> github::versions::Version {
        github::versions::Version {
            repo: "agoura/violet-test-app".into(),
            tag: tag.into(),
            commit: "c".repeat(40),
            asset: github::ReleaseAsset {
                name: "lbtest-aarch64.elf".into(),
                url: format!("https://example.com/{tag}/lbtest-aarch64.elf"),
                size: 1_819_208,
                kind: github::AssetKind::Elf,
                tag: Some(tag.into()),
                digest: Some(digest.into()),
                policy: None,
            },
        }
    }

    #[test]
    fn catalog_selection_picks_the_catalog_tag_not_the_newest_release() {
        // fetch_versions returns releases newest first: v1.0.1 leads.
        let versions = vec![
            pinned_version("v1.0.1", &"b".repeat(64)),
            pinned_version("v1.0.0", &"a".repeat(64)),
        ];
        // The catalog pins v1.0.0: exactly v1.0.0 is selected, even though
        // v1.0.1 is newer and listed first (the v1.0.0 defect landed
        // v1.0.1 here).
        let app = fleet_app("v1.0.0", &"a".repeat(64));
        let selected = select_catalog_version(&versions, &app).unwrap();
        assert_eq!(selected.tag, "v1.0.0");
        assert_eq!(selected.asset.digest.as_deref(), Some("a".repeat(64).as_str()));
        // The catalog pins v1.0.1: v1.0.1 is selected.
        let app = fleet_app("v1.0.1", &"b".repeat(64));
        assert_eq!(select_catalog_version(&versions, &app).unwrap().tag, "v1.0.1");
        // A pin that does not match the tagged release's published digest
        // refuses, as does a tag the repo does not carry.
        let app = fleet_app("v1.0.0", &"b".repeat(64));
        assert!(select_catalog_version(&versions, &app).is_err());
        let app = fleet_app("v9.9.9", &"a".repeat(64));
        assert!(select_catalog_version(&versions, &app).is_err());
    }

    #[test]
    fn pinned_updates_never_downgrade_below_the_installed_release() {
        // Newest first, as fetch_versions returns them.
        let versions = vec![
            pinned_version("v1.0.1", &"b".repeat(64)),
            pinned_version("v1.0.0", &"a".repeat(64)),
        ];
        // Catalog at the installed release or above it: allowed.
        let app = fleet_app("v1.0.0", &"a".repeat(64));
        assert!(check_no_downgrade(&versions, &app, Some("v1.0.0")).is_ok());
        let app = fleet_app("v1.0.1", &"b".repeat(64));
        assert!(check_no_downgrade(&versions, &app, Some("v1.0.0")).is_ok());
        // Catalog below the installed release: refused, installed kept.
        let app = fleet_app("v1.0.0", &"a".repeat(64));
        let err = check_no_downgrade(&versions, &app, Some("v1.0.1")).unwrap_err();
        assert!(err.contains("older than the installed"), "{err}");
        // No receipt, or an installed tag the repo no longer lists: no
        // floor, as in stock.
        assert!(check_no_downgrade(&versions, &app, None).is_ok());
        assert!(check_no_downgrade(&versions, &app, Some("v0.9.0")).is_ok());
    }

    #[test]
    fn the_default_catalog_url_is_the_public_copy() {
        assert_eq!(
            catalog_url(),
            "https://raw.githubusercontent.com/agoura/launchbay-violet/main/violet-catalog.json"
        );
    }
}
