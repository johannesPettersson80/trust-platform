//! Specification 34 TARGET-11, "Signing in": the fingerprint as `ssh` prints it, and truST's own
//! known-hosts file.

use base64::engine::general_purpose::STANDARD;
use base64::Engine;

use super::*;

/// A throwaway Ed25519 public key that `ssh-keygen -t ed25519` made on 16 December 2026, and the
/// fingerprint that OpenSSH's `ssh-keygen -E sha256 -lf` printed for it: the expected value comes
/// from OpenSSH, not from this code.
const PROBE_KEY: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIEr+Gwqou2030t8VidC5KW6QwS/Nkf0W22cbovyVL8jH";
const PROBE_FINGERPRINT: &str = "SHA256:9dCcntjFjk8h/66cnys/e+ytdU3xSnwtKnC5bG4oAwI";

fn probe() -> HostKey {
    HostKey {
        algorithm: String::from("ssh-ed25519"),
        blob: STANDARD.decode(PROBE_KEY).unwrap(),
    }
}

fn other() -> HostKey {
    let mut key = probe();
    let last = key.blob.len() - 1;
    key.blob[last] ^= 1;
    key
}

#[test]
fn the_fingerprint_is_the_one_ssh_prints() {
    // TARGET-11: `SHA256:` and the unpadded base64 of the SHA-256 of the key. Catches padding,
    // hexadecimal, or a hash of the base64 text instead of the key's bytes.
    assert_eq!(probe().fingerprint(), PROBE_FINGERPRINT);
}

#[test]
fn a_known_key_is_trusted_an_unknown_one_asked_for_and_a_changed_one_refused() {
    // TARGET-11: the first connection asks, a later one with the same key passes, and one whose
    // key differs is refused, never accepted silently. The pattern `[host]:port` of another
    // port names another server.
    let file = format!(
        "# truST's known hosts\n{}\n[192.168.7.2]:2222 ssh-ed25519 {}\n",
        line("192.168.7.2", &probe()),
        STANDARD.encode(&other().blob)
    );
    assert_eq!(
        line("192.168.7.2", &probe()),
        format!("192.168.7.2 ssh-ed25519 {PROBE_KEY}")
    );
    assert_eq!(trust(&file, "192.168.7.2", &probe()), Trust::Known);
    assert_eq!(trust(&file, "beaglebone.local", &probe()), Trust::Unknown);
    assert_eq!(
        trust(&file, "192.168.7.2", &other()),
        Trust::Changed { known: probe() }
    );
    assert_eq!(
        trust(&file, "[192.168.7.2]:2222", &probe()),
        Trust::Changed { known: other() }
    );
}

#[test]
fn a_changed_key_is_refused_with_both_fingerprints_and_the_way_on() {
    // TARGET-11's refusal, word for word.
    let file = std::path::Path::new("/home/user/.local/share/trust/ssh/known_hosts");
    assert_eq!(
        changed_message("192.168.7.2", &other(), &probe(), file),
        format!(
            "192.168.7.2's host key is {}, not {PROBE_FINGERPRINT} as truST knows it; check the \
             computer, and if it was set up anew, remove its line from \
             /home/user/.local/share/trust/ssh/known_hosts",
            other().fingerprint()
        )
    );
}

#[test]
fn a_confirmed_key_is_kept_in_a_file_of_its_user_alone() {
    // TARGET-11: truST keeps the confirmed key in its own known-hosts file, `ssh/known_hosts` in
    // truST's data folder. Catches a file that other users of the computer may change, which would
    // let them plant a key.
    let data = std::env::temp_dir().join(format!(
        "trust-known-hosts-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let file = known_hosts_file(&data);
    assert!(file.ends_with("ssh/known_hosts"));
    assert_eq!(read(&file), Ok(String::new()));
    add(&file, "192.168.7.2", &probe()).unwrap();
    let text = read(&file).unwrap();
    assert_eq!(trust(&text, "192.168.7.2", &probe()), Trust::Known);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode =
            |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&file), 0o600);
        assert_eq!(mode(file.parent().unwrap()), 0o700);
    }
    std::fs::remove_file(&file).unwrap();
    std::fs::remove_dir(file.parent().unwrap()).unwrap();
    std::fs::remove_dir(&data).unwrap();
}
