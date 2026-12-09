//! The versions that every lock of the repository must hold (specification 24, "Dependency
//! Exceptions"): the `curve25519-dalek` under the signature check's `ed25519-dalek` (advisory
//! RUSTSEC-2026-0620) holds 5.1.0 or later, which fixes the scalar multiplication of the AVX-512
//! backend; every `pin-project-lite` is a release that crates.io has not yanked; every
//! `serde_json` holds 1.0.157 or later, which fixes its raw values (RUSTSEC-2026-0649 and
//! RUSTSEC-2026-0650); and every `serde`, `serde_core` and `serde_derive` holds 1.0.230 or later,
//! newer than every release of them that crates.io has yanked. The pins share this module, which
//! reads every lock that the supply-chain gate audits.

use alloc::vec::Vec;

/// The locks that the supply-chain gate checks, each of which builds this crate: the workspace's,
/// the two fuzz workspaces' and the two boards' firmware. Included, so that a changed lock
/// rebuilds the test.
const LOCKS: [(&str, &str); 5] = [
    ("Cargo.lock", include_str!("../../../../../Cargo.lock")),
    (
        "fuzz/Cargo.lock",
        include_str!("../../../../../fuzz/Cargo.lock"),
    ),
    (
        "crates/trust-ads-server/fuzz/Cargo.lock",
        include_str!("../../../../../crates/trust-ads-server/fuzz/Cargo.lock"),
    ),
    (
        "firmware/trust-esp32c6/Cargo.lock",
        include_str!("../../../../../firmware/trust-esp32c6/Cargo.lock"),
    ),
    (
        "firmware/trust-stm32u5a9/Cargo.lock",
        include_str!("../../../../../firmware/trust-stm32u5a9/Cargo.lock"),
    ),
];

/// The versions of the package `name` in `lock`, whose `version` line follows its `name` line.
fn versions<'a>(lock: &'a str, name: &str) -> Vec<&'a str> {
    let quoted = |line: &'a str, key: &str| {
        line.strip_prefix(key)
            .and_then(|rest| rest.strip_prefix(" = \""))
            .and_then(|rest| rest.strip_suffix('"'))
    };
    let mut found = Vec::new();
    let mut lines = lock.lines().map(str::trim);
    while let Some(line) = lines.next() {
        if quoted(line, "name") == Some(name)
            && let Some(version) = lines.next().and_then(|next| quoted(next, "version"))
        {
            found.push(version);
        }
    }
    found
}

/// `version` of the package `name` as (major, minor, patch).
fn numbers(name: &str, version: &str) -> (u64, u64, u64) {
    let mut parts = version.split('.').map(|part| {
        part.parse()
            .unwrap_or_else(|_| panic!("{name} {version} is not a plain major.minor.patch version"))
    });
    let mut next = || parts.next().unwrap_or(0);
    (next(), next(), next())
}

// Worked by hand from RUSTSEC-2026-0620: the AVX-512 backend of curve25519-dalek 1.1.0 to 5.0.0
// could compute a wrong scalar multiplication with an attacker-chosen point, and 5.1.0 is the first
// fixed version. The release packages build no AVX-512 backend, but a host-native build with
// `-C target-cpu=native` selects it on a computer with AVX-512, and every lock held 5.0.0 until 29
// November 2026. Catches a dependency update or a merged lock that brings an affected version back.
#[test]
fn every_lock_holds_a_curve25519_dalek_with_the_avx512_fix() {
    for (path, lock) in LOCKS {
        let locked = versions(lock, "curve25519-dalek");
        assert!(
            !locked.is_empty(),
            "{path} locks no curve25519-dalek, which ed25519-dalek needs"
        );
        for version in locked {
            assert!(
                numbers("curve25519-dalek", version) >= (5, 1, 0),
                "{path}: curve25519-dalek {version} is affected by RUSTSEC-2026-0620"
            );
        }
    }
}

// Worked by hand from crates.io and the release notes of pin-project-lite 0.2.19: crates.io has
// yanked every release from 0.2.7 to 0.2.18, and 0.2.19 (2 December 2026) fixes parsing bugs
// through which the macro accepted declarations that break the drop guarantee of a pinned value or
// bypass its checks. Four locks held 0.2.17, which was yanked on 2 December 2026; cargo-audit's
// check of yanked packages then failed the supply-chain gate on every run. Catches a dependency
// update or a merged lock that brings a yanked release back.
#[test]
fn every_lock_holds_a_pin_project_lite_that_crates_io_has_not_yanked() {
    assert!(
        !versions(LOCKS[0].1, "pin-project-lite").is_empty(),
        "Cargo.lock locks no pin-project-lite, which tokio needs"
    );
    for (path, lock) in LOCKS {
        for version in versions(lock, "pin-project-lite") {
            assert!(
                numbers("pin-project-lite", version) >= (0, 2, 19),
                "{path}: crates.io yanked pin-project-lite {version}"
            );
        }
    }
}

// Worked by hand from RUSTSEC-2026-0649 and RUSTSEC-2026-0650 (7 December 2026): with serde_json's
// `raw_value` feature, which trust-runtime-services enables in the runtime's build, a crafted input
// with the key "$serde_json::private::RawValue" overflowed the stack of serde_json 1.0.152 and
// earlier while it parsed a `Value`, past its nesting limit of 128, and a `RawValue` deserialized
// from a `Map` could hold more than one JSON value. 1.0.157 is the first fixed version, and every
// lock held 1.0.152 until 7 December 2026. Catches a dependency update or a merged lock that brings
// an affected version back.
#[test]
fn every_lock_holds_a_serde_json_with_the_raw_value_fixes() {
    assert!(
        !versions(LOCKS[0].1, "serde_json").is_empty(),
        "Cargo.lock locks no serde_json, which the runtime's web server needs"
    );
    for (path, lock) in LOCKS {
        for version in versions(lock, "serde_json") {
            assert!(
                numbers("serde_json", version) >= (1, 0, 157),
                "{path}: serde_json {version} is affected by RUSTSEC-2026-0649 and RUSTSEC-2026-0650"
            );
        }
    }
}

// Worked by hand from crates.io and serde's release notes: crates.io yanked serde, serde_core and
// serde_derive 1.0.229 on 8 December 2026, which every lock held, so cargo-audit's check of yanked
// packages failed the supply-chain gate on every run, main's included. 1.0.230, published the same
// day, is the release after it, and the manifests require it; the releases that crates.io yanked
// before (serde 0.7.6, 1.0.31 and 1.0.95, serde_derive 1.0.31) are older still. Catches a dependency
// update or a merged lock that brings a yanked release back.
#[test]
fn every_lock_holds_a_serde_that_crates_io_has_not_yanked() {
    assert!(
        !versions(LOCKS[0].1, "serde").is_empty(),
        "Cargo.lock locks no serde, which the runtime's configuration needs"
    );
    for (path, lock) in LOCKS {
        for name in ["serde", "serde_core", "serde_derive"] {
            for version in versions(lock, name) {
                assert!(
                    numbers(name, version) >= (1, 0, 230),
                    "{path}: {name} {version} is older than 1.0.230, and crates.io yanked 1.0.229"
                );
            }
        }
    }
}
