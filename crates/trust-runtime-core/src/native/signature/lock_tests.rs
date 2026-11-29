//! The `curve25519-dalek` under the signature check's `ed25519-dalek` (advisory RUSTSEC-2026-0620,
//! specification 24 "Dependency Exceptions"): every lock of the repository holds 5.1.0 or later,
//! which fixes the scalar multiplication of the AVX-512 backend.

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

/// `version` as (major, minor, patch).
fn numbers(version: &str) -> (u64, u64, u64) {
    let mut parts = version.split('.').map(|part| {
        part.parse().unwrap_or_else(|_| {
            panic!("curve25519-dalek {version} is not a plain major.minor.patch version")
        })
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
                numbers(version) >= (5, 1, 0),
                "{path}: curve25519-dalek {version} is affected by RUSTSEC-2026-0620"
            );
        }
    }
}
