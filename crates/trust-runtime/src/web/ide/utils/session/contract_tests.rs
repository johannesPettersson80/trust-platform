use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use std::time::{SystemTime, UNIX_EPOCH};

use super::*;

fn session(expires_at: u64) -> IdeSessionEntry {
    IdeSessionEntry {
        role: IdeRole::Viewer,
        expires_at,
        open_paths: BTreeSet::new(),
    }
}

#[test]
fn expiry_removes_deadline_equal_to_current_second() {
    let mut state = IdeStateInner::default();
    state.sessions.insert("expired".to_string(), session(100));
    state.sessions.insert("future".to_string(), session(101));

    prune_expired(&mut state, 100);
    assert!(!state.sessions.contains_key("expired"));
    assert!(state.sessions.contains_key("future"));
}

#[test]
fn pruning_without_expired_sessions_preserves_state() {
    let mut state = IdeStateInner::default();
    state.sessions.insert("future".to_string(), session(101));
    prune_expired(&mut state, 100);
    assert_eq!(state.sessions.len(), 1);
    assert!(state.sessions.contains_key("future"));
}

#[test]
fn session_removal_clears_all_session_owned_state() {
    let mut state = IdeStateInner::default();
    state.sessions.insert("remove".to_string(), session(100));
    state.frontend_telemetry_by_session.insert(
        "remove".to_string(),
        WebIdeFrontendTelemetry {
            bootstrap_failures: 1,
            ..WebIdeFrontendTelemetry::default()
        },
    );
    state
        .analysis_cache
        .insert("remove".to_string(), IdeAnalysisCacheEntry::default());
    state.documents.insert(
        "main.st".to_string(),
        IdeDocumentEntry {
            content: String::new(),
            version: 1,
            opened_by: BTreeSet::from(["remove".to_string(), "keep".to_string()]),
            last_save: None,
        },
    );

    remove_session(&mut state, "remove");
    assert!(!state.sessions.contains_key("remove"));
    assert!(!state.frontend_telemetry_by_session.contains_key("remove"));
    assert!(!state.analysis_cache.contains_key("remove"));
    assert_eq!(
        &state.documents["main.st"].opened_by,
        &BTreeSet::from(["keep".to_string()])
    );
}

#[test]
fn session_removal_preserves_other_session_authority_and_cache() {
    let mut state = IdeStateInner::default();
    state.sessions.insert("remove".to_string(), session(100));
    state.sessions.insert("keep".to_string(), session(200));
    state
        .analysis_cache
        .insert("remove".to_string(), IdeAnalysisCacheEntry::default());
    state
        .analysis_cache
        .insert("keep".to_string(), IdeAnalysisCacheEntry::default());

    remove_session(&mut state, "remove");
    assert!(state.sessions.contains_key("keep"));
    assert!(state.analysis_cache.contains_key("keep"));
}

#[test]
fn removing_unknown_session_is_idempotent() {
    let mut state = IdeStateInner::default();
    state.sessions.insert("keep".to_string(), session(200));
    remove_session(&mut state, "unknown");
    assert_eq!(state.sessions.len(), 1);
}

#[test]
fn generated_session_token_is_url_safe_unpadded_32_byte_value() {
    for _ in 0..16 {
        let token = generate_token().expect("the system's random source gives a token");
        assert_eq!(
            URL_SAFE_NO_PAD
                .decode(token.as_bytes())
                .expect("decode token")
                .len(),
            32
        );
        assert!(!token.contains('='));
        assert!(token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')));
    }
}

#[test]
fn current_time_is_a_unix_epoch_second() {
    let before = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_secs();
    let observed = now_secs();
    let after = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_secs();
    assert!((before..=after).contains(&observed));
}

/// A random source that fills every byte with one value, so that the token is known.
struct FillRng(u8);

impl TryRng for FillRng {
    type Error = std::io::Error;

    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        Ok(u32::from(self.0))
    }

    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        Ok(u64::from(self.0))
    }

    fn try_fill_bytes(&mut self, destination: &mut [u8]) -> Result<(), Self::Error> {
        destination.fill(self.0);
        Ok(())
    }
}

/// A random source with no entropy: every request fails.
struct FailingRng;

impl TryRng for FailingRng {
    type Error = std::io::Error;

    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        Err(std::io::Error::other("entropy unavailable"))
    }

    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        Err(std::io::Error::other("entropy unavailable"))
    }

    fn try_fill_bytes(&mut self, _destination: &mut [u8]) -> Result<(), Self::Error> {
        Err(std::io::Error::other("entropy unavailable"))
    }
}

/// The token is the source's 32 bytes in URL-safe base64 without padding (specification 11,
/// 6.8.1e). Worked by hand for 32 bytes of 0xFF: 256 bits are 42 groups of six one-bits, each 63,
/// `_` in the URL-safe alphabet (RFC 4648 section 5), and four one-bits, which two zero-bits
/// complete to 60, `8`; no `=` follows. Wrong behaviour caught: another byte count, the standard
/// alphabet (`/`) or padding.
#[test]
fn a_session_token_is_the_sources_32_bytes_in_url_safe_base64() {
    let token = generate_token_with_rng(&mut FillRng(0xFF)).expect("a token");
    assert_eq!(token, format!("{}8", "_".repeat(42)));
}

/// A failure of the random source issues no token: the session route answers with an internal
/// error, HTTP status 500 (specification 11, 6.8.1e). Wrong behaviour caught: the token as it was
/// generated before checklist G429, which ignored the failure and issued 32 zero bytes, the same
/// token for every session.
#[test]
fn a_failure_of_the_random_source_issues_no_token() {
    let error = generate_token_with_rng(&mut FailingRng).expect_err("no token");
    assert_eq!(
        (error.kind(), error.status_code()),
        (IdeErrorKind::Internal, 500),
        "{error}"
    );
    assert!(
        error
            .to_string()
            .contains("secure random source failed: entropy unavailable"),
        "{error}"
    );
}
