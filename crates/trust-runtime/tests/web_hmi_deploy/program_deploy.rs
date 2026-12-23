//! Specification 39 §16.3 and §16.4 item 6, with specification 34 §11.2: a program deployment
//! through `POST /api/deploy` and the active HMI's bindings: the image it brings is checked, never
//! its sources; the bindings it breaks refuse it, and no problem the active bundle has already; an
//! updated bundle comes with it; broken bindings may be accepted; what cannot be read is refused;
//! and the check comes after the deployment's own checks and before the resource's state.

use super::*;

/// A program that uses a block of a library its project keeps outside `src/`, so its source does
/// not compile alone.
const USES_A_LIBRARY: &str = r#"
PROGRAM Main
VAR
    Level : REAL;
    Smoothing : LIBRARY_FILTER;
END_VAR
    Smoothing();
END_PROGRAM
"#;

pub(super) const RENAMED: &str =
    "PROGRAM Main\nVAR\n    Height : REAL;\n    Setpoint : REAL;\nEND_VAR\nEND_PROGRAM\n";

/// Stops the program as the control `shutdown` does and waits until the resource is Stopped, which
/// a program deployment needs (specification 34 §11.2, decision Q11).
pub(super) fn stop_program(running: &Running) {
    running.handle.stop_program();
    let deadline = Instant::now() + Duration::from_secs(5);
    while running.handle.state() != trust_runtime::scheduler::ResourceState::Stopped {
        assert!(Instant::now() < deadline, "the resource stops");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The image `source` builds to, base64, as a deployment brings it (specification 44 §8.8): the
/// image the debug control holds of a harness that runs the program.
pub(super) fn image_of(source: &str) -> String {
    let mut harness =
        trust_runtime::harness::TestHarness::from_source(source).expect("the program builds");
    let debug = trust_runtime::debug::DebugControl::new();
    harness.runtime_mut().set_debug_control(debug.clone());
    harness.cycle();
    let image = debug.program_image().expect("the image of the program");
    STANDARD.encode(image.image().bytes())
}

/// A deployment of the program `RENAMED`, its image with its source, as a client deploys one.
pub(super) fn project_deploy(base: &str, extra: Value) -> (u16, Value) {
    let mut body = json!({
        "program_tpi_b64": image_of(RENAMED),
        "sources": [{ "path": "src/main.st", "content": RENAMED }],
    });
    if let (Some(body), Some(extra)) = (body.as_object_mut(), extra.as_object()) {
        body.extend(extra.clone());
    }
    let (status, answer, _) = post(base, "/api/deploy", body, &[]);
    (status, answer)
}

#[test]
fn a_program_deployment_that_would_break_bindings_lists_them_and_changes_nothing() {
    let plant = plant("program-breaks", WebAuthMode::Local, None);
    let (status, answer) = project_deploy(&plant.running.base, json!({}));
    assert_eq!(status, 409, "{answer}");
    let broken = &answer["broken"][0];
    assert_eq!(
        (&broken["file"], &broken["line"]),
        (&json!("hmi/pages/overview.toml"), &json!(11)),
        "{answer}"
    );
    assert!(
        broken["message"]
            .as_str()
            .is_some_and(|message| message.contains("Main.Level")),
        "{answer}"
    );
    assert!(
        answer["error"]
            .as_str()
            .is_some_and(|error| error.contains("break")),
        "{answer}"
    );
    let root = plant_root(&plant);
    assert!(!root.join("src/main.st").exists(), "nothing was written");
}

/// Specification 11, `POST /api/deploy/check`, and specification 39 §16.4 item 6: the check of a
/// program deployment that would break the HMI's bindings answers as the deployment does, in any
/// state, with the bindings, and writes nothing. Catches a check that leaves out the binding check,
/// so that the web IDE's deploy task stops the program for a deployment that the runtime then
/// refuses (G420).
#[test]
fn the_check_of_a_program_deployment_that_would_break_bindings_answers_as_the_deployment() {
    let plant = plant("program-breaks-check", WebAuthMode::Local, None);
    let body = json!({
        "program_tpi_b64": image_of(RENAMED),
        "sources": [{ "path": "src/main.st", "content": RENAMED }],
    });
    let (checked_status, checked, _) =
        post(&plant.running.base, "/api/deploy/check", body.clone(), &[]);
    let written = plant_root(&plant).join("src/main.st").exists();
    let (status, answer, _) = post(&plant.running.base, "/api/deploy", body, &[]);
    assert_eq!(status, 409, "{answer}");
    assert_eq!((checked_status, &checked), (status, &answer));
    assert!(!written, "the check wrote nothing");
}

#[test]
fn the_program_deploys_together_with_an_updated_bundle() {
    let plant = plant("program-with-hmi", WebAuthMode::Local, None);
    stop_program(&plant.running);
    let updated = bundle("Updated", "Main.Height");
    let (status, answer) = project_deploy(&plant.running.base, json!({ "hmi": updated.to_json() }));
    assert_eq!(status, 200, "{answer}");
    assert_eq!(
        answer["hmi"]["active"],
        json!(updated.short_version()),
        "{answer}"
    );
    let root = plant_root(&plant);
    assert!(root.join("src/main.st").exists(), "the program was written");
    assert_eq!(
        page_data(&plant.running.base, &[])["page"]["model"]["title"],
        json!("Updated")
    );
}

#[test]
fn accepting_broken_bindings_deploys_the_program_alone() {
    let plant = plant("program-accept", WebAuthMode::Local, None);
    stop_program(&plant.running);
    let (status, answer) = project_deploy(
        &plant.running.base,
        json!({ "accept_broken_bindings": true }),
    );
    assert_eq!(status, 200, "{answer}");
    assert!(
        answer["broken"]
            .as_array()
            .is_some_and(|broken| broken.len() == 1),
        "the bindings that stay broken are named: {answer}"
    );
    assert!(plant_root(&plant).join("src/main.st").exists());
}

/// Specification 39 §16.4 item 6: a deployment that brings only an image, as `trust-runtime ctl
/// install` builds one, is checked against the active bundle's bindings before anything is written.
/// `RENAMED` has `Main.Height` where the active bundle binds `Main.Level`. Catches a check that
/// looks only at the sources a deployment brings, which let the image break the binding unseen.
#[test]
fn a_deployment_that_brings_only_an_image_is_checked_against_the_active_bundle() {
    let plant = plant("program-image-only", WebAuthMode::Local, None);
    stop_program(&plant.running);
    let (status, answer, _) = post(
        &plant.running.base,
        "/api/deploy",
        json!({ "program_tpi_b64": image_of(RENAMED) }),
        &[],
    );
    assert_eq!(status, 409, "{answer}");
    assert!(
        answer["broken"][0]["message"]
            .as_str()
            .is_some_and(|message| message.contains("Main.Level")),
        "{answer}"
    );
    assert!(
        !plant_root(&plant).join("program.tpi").exists(),
        "nothing was written"
    );
}

/// Specification 39 §16.2 item 2 and §16.4 item 6: a deployment is checked against the image it
/// brings, which is the program that will run, never against the source files that come with it.
/// The image declares `Main.Level`, which the active bundle binds; the sources declare only
/// `Main.Height`. Catches a check that compiles the sources: it lists `Main.Level` as broken.
#[test]
fn a_deployment_is_checked_against_its_image_never_the_sources_it_brings() {
    let plant = plant("program-image-not-sources", WebAuthMode::Local, None);
    stop_program(&plant.running);
    let (status, answer, _) = post(
        &plant.running.base,
        "/api/deploy",
        json!({
            "program_tpi_b64": image_of(PROGRAM),
            "sources": [{ "path": "src/main.st", "content": RENAMED }],
        }),
        &[],
    );
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["ok"], json!(true), "{answer}");
    assert_eq!(answer["broken"], json!([]), "{answer}");
    assert!(
        plant_root(&plant).join("program.tpi").exists(),
        "the image was written"
    );
}

/// Specification 39 §16.4 item 6: the source files a deployment brings are not compiled, so sources
/// that use a block of a library outside `src/`, which do not compile alone, do not refuse it. The
/// image keeps `Main.Level`, which the active bundle binds. Catches a check that compiles the
/// sources it is sent: it refuses the deployment because they do not compile.
#[test]
fn a_deployment_whose_sources_use_a_library_is_not_refused_for_them() {
    let plant = plant("program-sources-use-library", WebAuthMode::Local, None);
    stop_program(&plant.running);
    let (status, answer, _) = post(
        &plant.running.base,
        "/api/deploy",
        json!({
            "program_tpi_b64": image_of(PROGRAM),
            "sources": [{ "path": "src/main.st", "content": USES_A_LIBRARY }],
        }),
        &[],
    );
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["broken"], json!([]), "{answer}");
    assert!(
        plant_root(&plant).join("src/main.st").exists(),
        "the sources were written"
    );
}

/// Specification 39 §16.4 item 6: a deployment without an image installs no program, so an
/// updated bundle it carries, here with the runtime's I/O configuration, is checked against the
/// running program, as `POST /api/hmi/deploy` checks one. `Main.Gone` is no variable of it.
/// Catches an updated bundle that is activated unchecked because no new program came with it.
#[test]
fn an_updated_bundle_without_a_new_program_is_checked_against_the_running_program() {
    let plant = plant("program-bundle-only", WebAuthMode::Local, None);
    stop_program(&plant.running);
    let (status, answer, _) = post(
        &plant.running.base,
        "/api/deploy",
        json!({
            "hmi": bundle("Gone", "Main.Gone").to_json(),
            "io_toml": IO_TOML,
        }),
        &[],
    );
    assert_eq!(status, 422, "{answer}");
    assert_eq!(
        answer["error"],
        json!("the HMI bundle does not fit the running program"),
        "{answer}"
    );
    assert!(
        answer["problems"][0]["message"]
            .as_str()
            .is_some_and(|message| message.contains("Main.Gone")),
        "{answer}"
    );
    assert_eq!(
        page_data(&plant.running.base, &[])["page"]["model"]["title"],
        json!("First")
    );
}

/// Specification 39 §16.4 item 6 and specification 34 §11.2 (decision Q11): a program deployment
/// that passes the HMI's binding check is still taken only while the resource is Stopped; while
/// it runs, the answer is `resource_not_running` and nothing is written. Catches a deployment that
/// installs into a running resource, and a binding check that is skipped after the state check.
#[test]
fn a_program_deployment_that_passes_the_bindings_waits_for_a_stopped_resource() {
    let plant = plant("program-running", WebAuthMode::Local, None);
    let (status, answer) = project_deploy(
        &plant.running.base,
        json!({ "accept_broken_bindings": true }),
    );
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["ok"], json!(false), "{answer}");
    assert_eq!(
        answer["error_code"],
        json!("resource_not_running"),
        "{answer}"
    );
    assert!(
        !plant_root(&plant).join("src/main.st").exists(),
        "nothing is written"
    );
}

/// Specification 11, `POST /api/deploy`, and specification 39 §16.4 item 6: the HMI's bindings are
/// judged last, after the deployment's own checks, which a deployment answers whatever the state of
/// the resource. The runtime's installed policy requires signed deployments, and its program runs.
/// The unsigned deployment of `RENAMED`, which breaks a binding of the active bundle, the same one
/// accepting the broken bindings, and the check of the first are each answered with the policy's
/// refusal, and nothing is written. Catches the bindings judged first (409 with `broken`), the
/// state looked at before the signature (`resource_not_running`), and a check that answers
/// otherwise than the deployment (checklist G446).
#[test]
fn the_bindings_are_judged_after_the_deployments_own_checks() {
    let signed_deploys = format!(
        "{RUNTIME_TOML}\n[runtime.deploy]\nrequire_signed = true\nkeyring_path = \"security/deploy-keys.toml\"\n"
    );
    let plant = plant_configured(
        "program-signed-policy",
        WebAuthMode::Local,
        None,
        &signed_deploys,
    );
    let deployment = json!({
        "program_tpi_b64": image_of(RENAMED),
        "sources": [{ "path": "src/main.st", "content": RENAMED }],
    });
    let mut accepting = deployment.clone();
    accepting["accept_broken_bindings"] = json!(true);
    let policy = "signed deploy required by runtime.deploy.require_signed";
    for (route, body) in [
        ("/api/deploy", &deployment),
        ("/api/deploy", &accepting),
        ("/api/deploy/check", &deployment),
    ] {
        let (status, answer, _) = post(&plant.running.base, route, body.clone(), &[]);
        assert_eq!(status, 200, "{route}: {answer}");
        assert_eq!(answer["ok"], json!(false), "{route}: {answer}");
        assert!(
            answer["error"]
                .as_str()
                .is_some_and(|error| error.contains(policy)),
            "{route}: {answer}"
        );
        assert_eq!(answer.get("broken"), None, "{route}: {answer}");
        assert_eq!(answer.get("error_code"), None, "{route}: {answer}");
    }
    assert!(
        !plant_root(&plant).join("src/main.st").exists(),
        "nothing is written"
    );
}

/// Adds two problems to the active bundle of `plant` that no deployment causes: a page that binds
/// `Main.Gone`, which the running program lacks, and one that binds `Owner:Main.Level`, a value of a
/// runtime that has declared nothing (specification 39 §20, cross-runtime operation contract
/// refinement). The overview page still binds `Main.Level`, which the running program takes.
fn add_old_faults(plant: &Plant) {
    let pages = plant_root(plant).join("hmi/pages");
    std::fs::write(pages.join("gone.toml"), page("Gone", "Main.Gone")).expect("a page");
    std::fs::write(
        pages.join("remote.toml"),
        page("Remote", "Owner:Main.Level"),
    )
    .expect("a page");
}

/// Specification 39 §16.4 item 6: a deployment is refused only for the bindings it breaks, those
/// the running program takes and the new one does not. The active bundle has two problems already;
/// the new image keeps `Main.Level`, the binding that works. Catches a check that refuses for every
/// problem of the active bundle, which refused every deployment until the HMI was fixed.
#[test]
fn problems_the_active_bundle_has_already_do_not_refuse_a_deployment() {
    let plant = plant("program-old-faults", WebAuthMode::Local, None);
    add_old_faults(&plant);
    stop_program(&plant.running);
    let (status, answer, _) = post(
        &plant.running.base,
        "/api/deploy",
        json!({ "program_tpi_b64": image_of(PROGRAM) }),
        &[],
    );
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["ok"], json!(true), "{answer}");
    assert_eq!(answer["broken"], json!([]), "{answer}");
    assert!(
        plant_root(&plant).join("program.tpi").exists(),
        "the image was written"
    );
}

/// Specification 39 §16.4 item 6: a refusal lists the bindings the deployment breaks and none of
/// the problems the active bundle has already. `RENAMED` lacks `Main.Level`, which the running
/// program takes; `Main.Gone` and the undeclared remote value are broken before and after. Catches
/// a refusal that names the old problems as the deployment's.
#[test]
fn a_refused_deployment_lists_only_the_bindings_it_breaks() {
    let plant = plant("program-breaks-one", WebAuthMode::Local, None);
    add_old_faults(&plant);
    let (status, answer, _) = post(
        &plant.running.base,
        "/api/deploy",
        json!({ "program_tpi_b64": image_of(RENAMED) }),
        &[],
    );
    assert_eq!(status, 409, "{answer}");
    let broken = answer["broken"].as_array().expect("the broken bindings");
    assert_eq!(broken.len(), 1, "{answer}");
    assert_eq!(
        (&broken[0]["file"], &broken[0]["line"]),
        (&json!("hmi/pages/overview.toml"), &json!(11)),
        "{answer}"
    );
    assert!(
        !plant_root(&plant).join("program.tpi").exists(),
        "nothing was written"
    );
}

/// Specification 39 §16.4 item 6: an active bundle that cannot be read cannot be checked, so the
/// deployment is refused with 500 and nothing is written. Here a file in the `hmi` folder takes the
/// bundle over its size limit. Catches a check that reads such a bundle as empty and lets the
/// program through unchecked.
#[test]
fn a_deployment_is_refused_while_the_active_bundle_cannot_be_read() {
    let plant = plant("program-hmi-unreadable", WebAuthMode::Local, None);
    stop_program(&plant.running);
    let oversized = plant_root(&plant).join("hmi/oversized.bin");
    std::fs::write(
        &oversized,
        vec![0_u8; trust_runtime::hmi::bundle::MAX_BYTES + 1],
    )
    .expect("an oversized file");
    let (status, answer, _) = post(
        &plant.running.base,
        "/api/deploy",
        json!({ "program_tpi_b64": image_of(PROGRAM) }),
        &[],
    );
    let _ = std::fs::remove_file(&oversized);
    assert_eq!(status, 500, "{answer}");
    assert_eq!(answer["ok"], json!(false), "{answer}");
    assert!(
        answer["error"]
            .as_str()
            .is_some_and(|error| error.starts_with(
                "the HMI binding check could not run: the active HMI bundle cannot be read: "
            )),
        "{answer}"
    );
    assert!(
        !plant_root(&plant).join("program.tpi").exists(),
        "nothing was written"
    );
}

/// Specification 39 §16.4 item 6: an image that cannot be read cannot be checked, so the deployment
/// is refused with 422 and nothing is written. Catches an unreadable image let through unchecked.
#[test]
fn an_image_that_cannot_be_read_is_refused() {
    let plant = plant("program-image-unreadable", WebAuthMode::Local, None);
    stop_program(&plant.running);
    let (status, answer, _) = post(
        &plant.running.base,
        "/api/deploy",
        json!({ "program_tpi_b64": STANDARD.encode(b"not a program image") }),
        &[],
    );
    assert_eq!(status, 422, "{answer}");
    assert!(
        answer["error"]
            .as_str()
            .is_some_and(|error| error.starts_with("the program image cannot be read: ")),
        "{answer}"
    );
    assert!(
        !plant_root(&plant).join("program.tpi").exists(),
        "nothing was written"
    );
}

/// Specification 39 §16.2 and 44 §10.2: the header's reason comes before what the image holds. The
/// image of a later release, of the next kernel interface and with a section that this runtime does
/// not know (id 99 here), cannot be read, and the refusal says to rebuild the project. Catches the
/// answer "image has unknown section 99", which tells the user nothing to do.
#[test]
fn an_image_of_a_later_release_says_to_rebuild_the_project() {
    let plant = plant("program-image-later", WebAuthMode::Local, None);
    stop_program(&plant.running);
    let mut image = STANDARD.decode(image_of(RENAMED)).expect("the image");
    let word = |image: &[u8], at: usize| {
        u32::from_le_bytes(image[at..at + 4].try_into().expect("four bytes")) as usize
    };
    let next = trust_plc_abi::INTERFACE_VERSION + 1;
    image[18..20].copy_from_slice(&u16::try_from(next).expect("a small version").to_le_bytes());
    let table = word(&image, 116);
    image[table..table + 4].copy_from_slice(&99_u32.to_le_bytes());
    let end = table + 16 * word(&image, 112);
    let crc = trust_runtime_core::crc32::checksum(&image[12..end]);
    image[8..12].copy_from_slice(&crc.to_le_bytes());

    let (status, answer, _) = post(
        &plant.running.base,
        "/api/deploy",
        json!({ "program_tpi_b64": STANDARD.encode(&image) }),
        &[],
    );
    assert_eq!(status, 422, "{answer}");
    assert_eq!(
        answer["error"],
        json!(format!(
            "the program image cannot be read: kernel interface {next} required, this runtime has \
             {}: rebuild the project",
            trust_plc_abi::INTERFACE_VERSION
        ))
    );

    // A start of such a program gives the same reason, also under a name that its RESOURCE has not.
    let refused = trust_runtime::CompiledRuntime::load_deployed(image, "Main", 1_000_000)
        .expect_err("the start refuses it")
        .to_string();
    assert!(refused.contains("rebuild the project"), "{refused}");
}

/// Specification 39 §16.4 item 6: an updated bundle that comes with a new image must pass against
/// the new program. `RENAMED` lacks `Main.Level`, which the updated bundle binds and the running
/// program has. Catches an updated bundle checked against the running program.
#[test]
fn an_updated_bundle_is_checked_against_the_new_program() {
    let plant = plant("program-with-unfit-hmi", WebAuthMode::Local, None);
    stop_program(&plant.running);
    let (status, answer) = project_deploy(
        &plant.running.base,
        json!({ "hmi": bundle("Updated", "Main.Level").to_json() }),
    );
    assert_eq!(status, 422, "{answer}");
    assert_eq!(
        answer["error"],
        json!("the HMI bundle does not fit the new program"),
        "{answer}"
    );
    assert!(
        answer["problems"][0]["message"]
            .as_str()
            .is_some_and(|message| message.contains("Main.Level")),
        "{answer}"
    );
    assert!(
        !plant_root(&plant).join("src/main.st").exists(),
        "nothing was written"
    );
    assert_eq!(
        page_data(&plant.running.base, &[])["page"]["model"]["title"],
        json!("First")
    );
}

/// A project with the plant's configuration and the active bundle that binds `Main.Level`, served
/// by a runtime that holds no program.
fn holding_no_program(name: &str) -> (std::path::PathBuf, Running) {
    let root = project(
        name,
        &[("runtime.toml", RUNTIME_TOML), ("io.toml", IO_TOML)],
    );
    bundle("First", "Main.Level")
        .write(&root)
        .expect("the first bundle");
    let running = start_holding_no_program(&root, PROGRAM);
    (root, running)
}

/// Specification 39 §16.4 item 6: an updated bundle that comes without an image is checked against
/// the running program, so while the runtime holds no program it is refused with 503 and the
/// active bundle stays. The deployment brings the runtime's I/O configuration, as one that passes
/// its own checks does, since the bundle is judged after them (specification 11). Catches such a
/// bundle activated unchecked.
#[test]
fn an_updated_bundle_without_an_image_is_refused_while_the_runtime_holds_no_program() {
    let (_root, running) = holding_no_program("program-bundle-no-program");
    let (status, answer, _) = post(
        &running.base,
        "/api/deploy",
        json!({ "hmi": bundle("Second", "Main.Level").to_json(), "io_toml": IO_TOML }),
        &[],
    );
    assert_eq!(status, 503, "{answer}");
    assert_eq!(
        answer,
        json!({ "ok": false, "error": "the running program cannot be read" })
    );
    assert_eq!(
        page_data(&running.base, &[])["page"]["model"]["title"],
        json!("First")
    );
}

/// Specification 39 §16.4 item 6: while the runtime holds no program no binding works, so a
/// deployment breaks none. `RENAMED` lacks `Main.Level`, which the active bundle binds. Catches a
/// check against the new program alone, which refuses for bindings that no program took.
#[test]
fn a_deployment_into_a_runtime_that_holds_no_program_breaks_no_binding() {
    let (root, running) = holding_no_program("program-into-no-program");
    stop_program(&running);
    let (status, answer, _) = post(
        &running.base,
        "/api/deploy",
        json!({ "program_tpi_b64": image_of(RENAMED) }),
        &[],
    );
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["ok"], json!(true), "{answer}");
    assert_eq!(answer["broken"], json!([]), "{answer}");
    assert!(root.join("program.tpi").exists(), "the image was written");
}

/// Specification 34 STATE-08: a `restart` queued while the resource is Stopped starts the program
/// again, as in a runtime that `trust-runtime run` starts. Worked by hand: the program is stopped,
/// `POST /api/control` with a cold `restart` answers that the restart is queued, and the resource
/// runs again within 5 s. Catches a harness whose runner never reads the restart that the control
/// requests queue (until 6 December 2026, checklist G473, so no test of this harness could see a
/// stopped program start again after a rollback or a deployment).
#[test]
fn a_stopped_program_starts_again_when_a_restart_is_queued() {
    let plant = plant("restart-stopped", WebAuthMode::Local, None);
    stop_program(&plant.running);
    let (status, answer, _) = post(
        &plant.running.base,
        "/api/control",
        json!({"id": 1, "type": "restart", "params": {"mode": "cold"}}),
        &[],
    );
    assert_eq!((status, &answer["ok"]), (200, &json!(true)), "{answer}");
    assert_eq!(answer["result"]["status"], json!("restart queued"));
    let deadline = Instant::now() + Duration::from_secs(5);
    while plant.running.handle.state() != trust_runtime::scheduler::ResourceState::Running {
        assert!(
            Instant::now() < deadline,
            "the program starts again: {:?}",
            plant.running.handle.state()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}
