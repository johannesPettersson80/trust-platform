//! Installed program identity and controller actions (specification 25 §6.1).

use super::*;

#[test]
fn program_active_names_an_empty_store_apart_from_an_unknown_one() {
    // Catches a runtime without a program store read as an empty one, which would send the user
    // to Download for a program that is there.
    assert_eq!(Installed::read(Some(&Value::Null)), Installed::Empty);
    assert_eq!(Installed::read(None), Installed::Unknown);
    assert_eq!(
        Installed::read(Some(&json!({ "sequence": "3" }))),
        Installed::Unavailable
    );
    assert_eq!(
        Installed::read(Some(&json!({ "sequence": 3, "program_sha256": SHA256 }))),
        Installed::Program {
            sequence: 3,
            sha256: SHA256.to_owned()
        }
    );
}

#[test]
fn bad_program_identity_is_unavailable() {
    // Specification 25 §6.1: a malformed, incomplete or refused `program.active` lookup is
    // unavailable, distinct from an unqueried or unsupported lookup and from an empty store.
    // Catches a malformed identity accepted as a program or taken for an unqueried controller.
    assert_eq!(Installed::from_result(&json!({})), Installed::Unavailable);
    assert_eq!(Installed::from_result(&Value::Null), Installed::Unavailable);
    assert_eq!(
        Installed::from_result(&json!({ "active": null })),
        Installed::Empty
    );
    assert_eq!(
        Installed::from_result(&json!({
            "active": { "sequence": 4, "program_sha256": SHA256 }
        })),
        Installed::Program {
            sequence: 4,
            sha256: SHA256.to_owned()
        }
    );
    let short = &SHA256[..63];
    let mut non_hex = SHA256[..63].to_owned();
    non_hex.push('g');
    let mut non_ascii = SHA256[..62].to_owned();
    non_ascii.push('é');
    for bad in [
        json!({ "sequence": "3", "program_sha256": SHA256 }),
        json!({ "sequence": 3 }),
        json!({ "sequence": 3, "program_sha256": short }),
        json!({ "sequence": 3, "program_sha256": non_hex }),
        json!({ "sequence": 3, "program_sha256": non_ascii }),
        json!({ "sequence": -1, "program_sha256": SHA256 }),
        json!({ "sequence": 3.5, "program_sha256": SHA256 }),
        json!(["not", "an", "object"]),
    ] {
        assert_eq!(Installed::read(Some(&bad)), Installed::Unavailable, "{bad}");
    }
    assert_eq!(Installed::Unavailable.identity(), json!("unavailable"));
    assert_eq!(Installed::Unknown.identity(), Value::Null);
    assert_ne!(
        Installed::Unavailable.identity(),
        Installed::Unknown.identity()
    );
    assert_eq!(Installed::Empty.identity(), json!("empty"));
    assert_eq!(
        Installed::refused("unsupported request", None),
        Installed::Unknown
    );
    assert_eq!(
        Installed::refused(" unsupported request ", Some("other")),
        Installed::Unknown
    );
    assert_eq!(
        Installed::refused("unsupported", Some("unsupported_request")),
        Installed::Unknown
    );
    for (error, code) in [
        ("the program store's flash failed", None),
        ("program store busy", Some("resource_busy")),
        ("forbidden: requires role viewer", Some("insufficient_role")),
    ] {
        assert_eq!(
            Installed::refused(error, code),
            Installed::Unavailable,
            "{error}"
        );
    }
}

#[test]
fn failed_identity_blocks_changes_but_not_stop() {
    // Specification 25 §6.1: an unreadable installed program identity disables Start when stopped
    // on a session, Download and Online Change, including a managed Online Change, but never Stop
    // or Resume; a debugger hold and the Simulator keep their own rules. Catches a failed lookup
    // that leaves a change available or that blocks the controls that do not install a program.
    let stopped = status("stopped", "admin");
    let stopped_bar = bar(&session(&stopped, Installed::Unavailable));
    assert_eq!(stopped_bar.state, "Stopped");
    assert_eq!(reason(&stopped_bar.start), UNVERIFIED);
    assert!(!stopped_bar.start.primary);
    assert_eq!(reason(&stopped_bar.download), UNVERIFIED);
    assert_eq!(reason(&stopped_bar.stop), "The program is stopped.");
    assert_eq!(
        reason(&stopped_bar.online_change),
        "The program is stopped. Download installs a program."
    );
    assert!(
        stopped_bar.restart.enabled,
        "Restart is not one of the blocked controls"
    );

    let running = status("running", "admin");
    let running_bar = bar(&session(&running, Installed::Unavailable));
    assert_eq!(reason(&running_bar.online_change), UNVERIFIED);
    assert!(running_bar.stop.enabled);
    assert!(running_bar.restart.enabled);
    assert!(running_bar.debug.enabled);
    assert_eq!(reason(&running_bar.start), "The program is running.");
    assert_eq!(
        reason(&running_bar.download),
        "Stop the program to download, or change it with Online Change."
    );

    let paused = status("paused", "admin");
    let paused_bar = bar(&session(&paused, Installed::Unavailable));
    assert_eq!(
        (paused_bar.start.id, paused_bar.start.label),
        ("resume", "Resume")
    );
    assert!(paused_bar.start.enabled && paused_bar.start.primary);
    assert!(paused_bar.stop.enabled);
    assert_eq!(reason(&paused_bar.online_change), UNVERIFIED);

    let mut held = status("paused", "admin");
    held["debug_hold"] = json!({ "reason": "breakpoint" });
    let held_bar = bar(&session(&held, Installed::Unavailable));
    assert!(held_bar.stop.enabled);
    assert_eq!(
        reason(&held_bar.online_change),
        "Continue the held scan before an Online Change."
    );
    assert_eq!(
        reason(&held_bar.start),
        "The debugger holds the program. Continue it in the debug toolbar."
    );

    let managed_running = Facts {
        owner: Owner::Managed,
        endpoint: None,
        process: Process::Running,
        connected: false,
        ..session(&running, Installed::Unavailable)
    };
    let managed_running_bar = bar(&managed_running);
    assert_eq!(reason(&managed_running_bar.online_change), UNVERIFIED);
    assert!(managed_running_bar.stop.enabled);

    let managed_stopped = Facts {
        owner: Owner::Managed,
        endpoint: None,
        process: Process::Stopped,
        connected: false,
        status: None,
        ..session(&stopped, Installed::Unavailable)
    };
    assert!(
        bar(&managed_stopped).start.enabled,
        "a managed Start launches its process"
    );

    let simulator = Facts {
        owner: Owner::Simulator,
        name: "Simulator",
        endpoint: None,
        process: Process::Running,
        connected: false,
        status: Some(&running),
        installed: Installed::Unavailable,
        saved_change: true,
        ..session(&running, Installed::Unavailable)
    };
    let simulator_bar = bar(&simulator);
    assert!(simulator_bar.stop.enabled);
    assert!(simulator_bar.online_change.enabled);
}

#[test]
fn an_unsupported_program_lookup_keeps_the_controls_available() {
    // Specification 25 §6.1: an explicitly unsupported lookup is distinct from an empty store and
    // from a failed lookup, so the existing controls and role rules remain. Catches an unsupported
    // runtime shown as `No program` or blocked for a program store it does not have.
    let stopped = status("stopped", "admin");
    let unsupported = Installed::refused("unsupported request", None);
    let unsupported_bar = bar(&session(&stopped, unsupported));
    assert_eq!(unsupported_bar.state, "Stopped");
    assert!(unsupported_bar.start.enabled && unsupported_bar.start.primary);
    assert!(unsupported_bar.download.enabled);
    let running = status("running", "admin");
    assert!(
        bar(&session(&running, Installed::Unknown))
            .online_change
            .enabled
    );
    let managed = Facts {
        owner: Owner::Managed,
        endpoint: None,
        process: Process::Running,
        connected: false,
        ..session(&running, Installed::Unknown)
    };
    assert!(bar(&managed).online_change.enabled);
    let viewer = status("running", "viewer");
    let viewer_bar = bar(&session(&viewer, Installed::Unknown));
    assert_eq!(
        reason(&viewer_bar.online_change),
        "Changing the running program needs the Admin role; this connection has the Viewer role."
    );
}

#[test]
fn a_successful_program_lookup_restores_the_changes() {
    // Specification 25 §6.1: Start, Download and Online Change wait only until a `program.active`
    // read succeeds. Catches a controller left blocked after the runtime answers its program again.
    let stopped = status("stopped", "admin");
    assert!(
        !bar(&session(&stopped, Installed::Unavailable))
            .start
            .enabled
    );
    assert!(
        !bar(&session(&stopped, Installed::Unavailable))
            .download
            .enabled
    );
    let recovered = bar(&session(&stopped, installed()));
    assert!(recovered.start.enabled && recovered.start.primary);
    assert!(recovered.download.enabled);
    let running = status("running", "admin");
    assert!(
        !bar(&session(&running, Installed::Unavailable))
            .online_change
            .enabled
    );
    assert!(bar(&session(&running, installed())).online_change.enabled);
    let managed_failed = Facts {
        owner: Owner::Managed,
        endpoint: None,
        process: Process::Running,
        connected: false,
        ..session(&running, Installed::Unavailable)
    };
    assert!(!bar(&managed_failed).online_change.enabled);
    let managed_recovered = Facts {
        installed: installed(),
        ..managed_failed
    };
    assert!(bar(&managed_recovered).online_change.enabled);
}
