#[test]
fn capabilities_answers_the_hosted_descriptor() {
    // Specification 34 §5.1.1 (HOST-02) and specification 11, the runtime device capabilities
    // contract: a computer runs, on an x86-64 or AArch64 CPU, compiled program images, 44.1
    // (specification 44 §4.4, §8.8), and no bytecode, whose engine is gone (§15),
    // cooperative-resource-v1 and numeric contract 1, has unqualified timing evidence and the wall
    // clock, has no maximum for any limit, since no bytecode is prepared (`null`, since a JSON
    // number that large is rounded), keeps 1,000 events by default and admits at most 1,000,000,
    // has no application slot and no maximum of memory for programs (specification 34 MEM-12), and
    // starts as a new process, so its last reset is null; it keeps no firmware slots and reports no
    // network, so both are null (specification 34 TARGET-04, ARCH-12). The wrong behaviours it catches: a
    // computer that answers a chip's descriptor (200 events, a slot, a memory for programs); a
    // computer of those CPUs that does not offer program images, or still offers bytecode; a
    // maximum left from the bytecode engine or a missing wall-clock capability; an unbounded limit
    // written as a number; a last reset, firmware slots or a network reported on a computer; and a
    // reply that leaves a member out, which a client reading the one shape of every runtime needs. The
    // components are those of the test below.
    let state = control_test_state(
        r#"
PROGRAM Main
END_PROGRAM
"#,
    );
    let response = handle_request_value(json!({"id": 9301, "type": "capabilities"}), &state, None);
    assert!(
        response.ok,
        "capabilities should answer: {:?}",
        response.error
    );
    let versions = if cfg!(any(target_arch = "x86_64", target_arch = "aarch64")) {
        json!(["44.1"])
    } else {
        json!([])
    };
    assert_eq!(
        response.result,
        Some(json!({
            "program_versions": versions,
            "scheduling_profiles": ["cooperative-resource-v1"],
            "numeric_contracts": ["1"],
            "timing_evidence": "unqualified",
            "capabilities": ["wall_clock"],
            "components": components(),
            "maxima": {
                "max_artifact_bytes": null,
                "max_preparation_bytes": null,
                "max_preparation_work": null,
                "validation.max_scratch_bytes": null,
                "validation.max_work": null,
                "max_construction_values": null,
                "max_construction_bytes": null,
                "max_process_image_bytes": null,
                "max_work": null,
                "max_construction_work": null,
                "max_call_depth": null,
            },
            "event_store_default": 1_000,
            "event_store_max": 1_000_000,
            "application_slot_bytes": null,
            "program_memory_bytes": null,
            "last_reset": null,
            "firmware": null,
            "network": null,
            "heap": null,
        })),
        "a computer answers the hosted descriptor with no last reset"
    );
}

/// Specification 34 Appendix H.3 and specification 52 RC-41, RC-43 and RC-44: the components that a
/// computer's runtime reports, by their names in order, each at version 1. A computer holds every
/// component that has landed, `analog`, `counter` and `pwm` on Linux alone, since their drivers use its
/// device files, and `openot` on Linux and macOS, whose programs share a memory; the OPC UA server and the ADS server are in a runtime that was built with them; and
/// the five system families (`net`, `serial`, `can`, `ethernet-frames`, `opcua-stack`) join with the
/// steps that bring them. Every reply to `capabilities` holds this list: a runtime that claimed a
/// system family too early would take a program whose library code it cannot run.
fn components() -> serde_json::Value {
    let linux = cfg!(target_os = "linux");
    let held = [
        ("access", true),
        ("ads-server", cfg!(feature = "ads-server")),
        ("analog", linux),
        ("cloud", true),
        ("control", true),
        ("counter", linux),
        ("debug", true),
        ("deploy", true),
        ("discovery", true),
        ("engine", true),
        ("gpio", true),
        ("identify", true),
        ("live-values", true),
        ("mesh", true),
        ("observability", true),
        ("opcua-server", cfg!(feature = "opcua-wire")),
        ("openot", cfg!(unix)),
        ("pwm", linux),
        ("simulation", true),
        ("traces", true),
        ("web-hmi", true),
    ];
    let named = held.iter().filter(|(_, held)| *held);
    named
        .map(|(name, _)| json!({"name": name, "version": 1}))
        .collect()
}
