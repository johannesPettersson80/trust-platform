//! The engine's own rules: the `seq` of a view and the result of a slow action. Every expected
//! value is worked out from the design line that each test names.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use super::{millis, DevicesEngine, WAITING_REFRESH_MS};
use crate::actions::Fleet;
use crate::fake_runtime::{FakeRuntime, Reply, Script};
use crate::gather::Budget;
use crate::request::{
    ActOp, ActRequest, GatherMode, HostFacts, HostSettings, RunMode, ViewOptions, ViewRequest,
};
use crate::test_project::{runtime_toml, TempFolder};
use crate::view::types::{HostEffect, OperationDone, Refresh, Tone};

/// The `trust-runtime` executable that a request names; the fake fleet never runs it.
const TRUST_RUNTIME: &str = "/opt/trust-runtime/trust-runtime";

/// How long a test waits for a background thread.
pub(super) const SLACK: Duration = Duration::from_secs(10);

/// How long the slow work of these tests takes. A test that waits for it fails the bound of
/// [`ANSWERED_BEFORE`] by a wide margin, so the bound measures waiting, not the machine's speed.
const SLOW_WORK: Duration = Duration::from_secs(2);

/// The bound of an answer that does not wait for the slow work. It is far below
/// [`SLOW_WORK`], so a loaded build server cannot fail it on its own.
const ANSWERED_BEFORE: Duration = Duration::from_millis(500);

/// A host in online mode whose control endpoint is `endpoint`.
pub(super) fn online(endpoint: &str) -> HostFacts {
    HostFacts {
        settings: HostSettings {
            mode: RunMode::Online,
            control_endpoint: endpoint.to_owned(),
            ..HostSettings::default()
        },
        ..HostFacts::default()
    }
}

/// One view request of `session` with the number `seq`.
fn view_of(session: &str, seq: u64, gather: GatherMode, host: HostFacts) -> ViewRequest {
    ViewRequest {
        session: session.to_owned(),
        seq,
        gather,
        project: None,
        workspace_folders: Vec::new(),
        view: ViewOptions::default(),
        host,
    }
}

/// Waits until the gather of `session` has arrived, as the extension's next polls take it: only a
/// view installs a gather a background thread has finished.
fn settle(engine: &DevicesEngine, session: &str, seq: &mut u64, host: &HostFacts) {
    let until = Instant::now() + SLACK;
    loop {
        *seq += 1;
        // A `none` gather still installs a finished gather; it never asks a target itself.
        let reply = engine.view(view_of(session, *seq, GatherMode::Cached, host.clone()));
        assert!(
            reply.error.is_none(),
            "the panel answered {:?}",
            reply.error
        );
        if !engine.gathering(session) {
            return;
        }
        assert!(Instant::now() < until, "the gather arrives");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Polls the panel of `session` until a view delivers results of slow actions, and returns them.
/// `seq` is the number of the last request; the next request takes the next number.
fn next_results(engine: &DevicesEngine, session: &str, seq: &mut u64) -> Vec<OperationDone> {
    let until = Instant::now() + SLACK;
    loop {
        *seq += 1;
        let reply = engine.view(view_of(
            session,
            *seq,
            GatherMode::Cached,
            HostFacts::default(),
        ));
        assert!(
            reply.error.is_none(),
            "the panel answered {:?}",
            reply.error
        );
        if !reply.operations_done.is_empty() {
            return reply.operations_done;
        }
        assert!(Instant::now() < until, "the result arrives in a later view");
        thread::sleep(Duration::from_millis(5));
    }
}

/// A [`Fleet`] whose scaffold of a new runtime is slow work of `takes`, which records when it
/// finished; no process is started.
struct SlowFleet {
    finished: Arc<AtomicBool>,
    takes: Duration,
}

impl Fleet for SlowFleet {
    fn add(
        &self,
        _executable: &Path,
        _fleet_root: &Path,
        name: &str,
        _template: &str,
    ) -> Result<Value, String> {
        thread::sleep(self.takes);
        self.finished.store(true, Ordering::SeqCst);
        Ok(json!({
            "name": name,
            "path": format!("runtimes/{name}"),
        }))
    }
}

/// The request that adds the runtime `cell` on this computer.
fn add_request() -> ActRequest {
    let values = Map::from_iter([
        ("where".to_owned(), json!("here")),
        ("name".to_owned(), json!("cell")),
    ]);
    ActRequest {
        wait: false,
        session: "dc-test".to_owned(),
        op: ActOp {
            action: "runtime.add".to_owned(),
            payload: json!({ "form": "runtime.add" }),
        },
        values,
        project: Some(PathBuf::from("/line")),
        host: HostFacts {
            runtime_executable: Some(PathBuf::from(TRUST_RUNTIME)),
            ..HostFacts::default()
        },
    }
}

#[test]
fn older_seq_is_not_gathered_twice() {
    // Design §1.5: "Each poll carries an increasing `seq`. ... Rust checks before projecting
    // whether the session has seen a newer `seq`. If it has, it returns the cache's projection
    // without a second gather." A wrong implementation asks the targets again for the older
    // poll, so every late reply restarts the gather.
    let runtime = FakeRuntime::start(Script::running());
    let engine = DevicesEngine::new();
    let host = online(&runtime.endpoint);
    let mut seq = 0_u64;

    seq += 1;
    let first = engine.view(view_of("dc-test", seq, GatherMode::Now, host.clone()));
    // The first view of a session is the loading shell, and it asks the targets again soon.
    assert_eq!(first.next_refresh_ms, WAITING_REFRESH_MS);
    settle(&engine, "dc-test", &mut seq, &host);
    assert_eq!(
        runtime.count("status"),
        1,
        "one gather asks the runtime once"
    );

    seq += 1;
    let second = engine.view(view_of("dc-test", seq, GatherMode::Now, host.clone()));
    assert_eq!(
        second.next_refresh_ms, WAITING_REFRESH_MS,
        "the view that starts a gather asks again soon"
    );
    settle(&engine, "dc-test", &mut seq, &host);
    assert_eq!(runtime.count("status"), 2);

    let older = engine.view(view_of("dc-test", 1, GatherMode::Now, host));
    assert!(
        !engine.gathering("dc-test"),
        "an older seq starts no gather"
    );
    assert_eq!(
        runtime.count("status"),
        2,
        "an older seq is never gathered twice"
    );
    assert_eq!(
        older.next_refresh_ms,
        millis(Budget::default().period),
        "an older seq is the cache's projection, not the loading shell"
    );
}

/// Specification 25 §5.11: what came of an action is said with a picture that was read after it.
/// Catches a picture from before that is taken for the new one, also from a gather that was out
/// already when the page asked, as it may have read the runtime before the action; and an action that
/// is never told, because somebody else asks for a new picture again and again.
#[test]
fn a_view_says_which_state_it_shows() {
    let runtime = FakeRuntime::start(Script::running().delayed(Duration::from_millis(100)));
    let engine = DevicesEngine::new();
    let host = online(&runtime.endpoint);
    let mut seq = 1;
    let _ = engine.view(view_of("dc-test", seq, GatherMode::Now, host.clone()));
    settle(&engine, "dc-test", &mut seq, &host);
    let mut ask = |gather| {
        seq += 1;
        let reply = engine.view(view_of("dc-test", seq, gather, host.clone()));
        (reply.wanted, reply.shown, runtime.count("status"))
    };
    assert_eq!(ask(GatherMode::Cached), (1, 1, 1));

    // The page asks, the action ends while that gather is out, and the page asks for it.
    let (first, shown, _) = ask(GatherMode::Now);
    assert_eq!((first, shown), (2, 1), "the picture at hand is from before");
    let (action, shown, _) = ask(GatherMode::Now);
    assert_eq!(action, 3);
    assert!(shown < action);
    // The side panel asks with every look, so that a newer state is always due.
    let until = Instant::now() + SLACK;
    let gathers = loop {
        let (_, shown, asked) = ask(GatherMode::Now);
        if shown >= action {
            break asked;
        }
        assert!(Instant::now() < until, "the picture after the action comes");
        thread::sleep(Duration::from_millis(5));
    };
    // The next gather may have begun with the same look; the one after it reads the action.
    assert!((3..=4).contains(&gathers), "{gathers} gathers");
}

/// Specification 25 §5.11: an installation that ends while no canvas is open puts its runtime into
/// the project all the same. There is no later view for its result, so the caller waits for it.
/// Catches a slow computer on which the result, and what it asks of VS Code, is lost.
#[test]
fn a_caller_without_a_view_gets_the_result_itself() {
    let engine = DevicesEngine::new();
    let fleet = SlowFleet {
        finished: Arc::new(AtomicBool::new(false)),
        takes: Duration::from_millis(200),
    };
    let request = ActRequest {
        wait: true,
        ..add_request()
    };

    let reply = engine.act_with(&request, Arc::new(fleet));

    assert_eq!(reply.pending, None);
    assert!(reply.ok, "{reply:?}");
    assert!(matches!(
        reply.effects.as_slice(),
        [HostEffect::Select { .. }]
    ));
}

#[test]
fn pending_operation_result_arrives_once_in_a_later_view() {
    // Design §1.4.1: "A slow action answers ... `pending` ... Its final `notice` and `effects`
    // arrive exactly once, in the `operations_done` of a later `devicesView` reply" (§1.5). A
    // wrong implementation loses the result, delivers it twice, or delivers it in `act` itself.
    let engine = DevicesEngine::new();
    let fleet = SlowFleet {
        finished: Arc::new(AtomicBool::new(false)),
        takes: Duration::from_millis(200),
    };

    let reply = engine.act_with(&add_request(), Arc::new(fleet));
    let pending = reply
        .pending
        .clone()
        .expect("an action that is still running answers with a pending operation");
    assert_eq!(reply.refresh, Refresh::Soon);
    assert_eq!(pending.pane, "form:runtime.add");
    assert_eq!(reply.effects, Vec::<HostEffect>::new());

    let mut seq = 0_u64;
    let delivered = next_results(&engine, "dc-test", &mut seq);
    assert_eq!(delivered.len(), 1, "the result arrives once");
    let done = &delivered[0];
    assert_eq!(
        done.operation, pending.operation,
        "the notice answers the operation that was announced"
    );
    assert_eq!(
        done.notice.as_ref().map(|notice| notice.pane.as_str()),
        Some("inspector:trust-fleet-v1:WyJydW50aW1lIiwicGFuZWwiLG51bGwsIm1hbmFnZWQ6Y2VsbCJd")
    );
    assert_eq!(
        done.notice.as_ref().map(|notice| notice.text.as_str()),
        Some("The runtime cell is ready, with a small program of its own.")
    );
    assert!(
        matches!(done.effects.as_slice(), [HostEffect::Select { .. }]),
        "the effects come with the result: {:?}",
        done.effects
    );

    seq += 1;
    let second = engine.view(view_of(
        "dc-test",
        seq,
        GatherMode::Cached,
        HostFacts::default(),
    ));
    assert_eq!(
        second.operations_done,
        Vec::<OperationDone>::new(),
        "each result is delivered exactly once"
    );
}

#[test]
fn a_view_answers_while_a_slow_action_runs() {
    // Design §1.5: "every devices command answers ... from the session", and "background threads
    // hold no ServerState lock". The action is slow work of two seconds. A wrong implementation runs
    // it while it holds the panel, so the view waits for it, and every poll of the panel
    // waits with it.
    let engine = DevicesEngine::new();
    let finished = Arc::new(AtomicBool::new(false));
    let fleet = SlowFleet {
        finished: Arc::clone(&finished),
        takes: SLOW_WORK,
    };

    let reply = engine.act_with(&add_request(), Arc::new(fleet));
    let pending = reply
        .pending
        .clone()
        .expect("an action that is still running answers pending");

    let started = Instant::now();
    let view = engine.view(view_of(
        "dc-test",
        1,
        GatherMode::Cached,
        HostFacts::default(),
    ));
    let waited = started.elapsed();
    assert!(
        waited < ANSWERED_BEFORE,
        "the view answered before the action's {SLOW_WORK:?} of work: {waited:?}"
    );
    assert!(
        !finished.load(Ordering::SeqCst),
        "the action is still running when the view answers"
    );
    assert_eq!(
        view.operations_done,
        Vec::<OperationDone>::new(),
        "the action has not finished"
    );

    let mut seq = 1_u64;
    let delivered = next_results(&engine, "dc-test", &mut seq);
    assert!(
        finished.load(Ordering::SeqCst),
        "the result arrives only after the action finished"
    );
    assert_eq!(delivered.len(), 1, "the finished action is delivered once");
    assert_eq!(delivered[0].operation, pending.operation);
}

/// One view request of the project `project` in the folder `folder`, as the extension sends it: the
/// workspace folder it has open, the project the user chose and the host's settings.
pub(super) fn project_view(
    seq: u64,
    gather: GatherMode,
    folder: &Path,
    project: &Path,
    host: &HostFacts,
) -> ViewRequest {
    ViewRequest {
        session: "dc-test".to_owned(),
        seq,
        gather,
        project: Some(project.to_path_buf()),
        workspace_folders: vec![folder.to_path_buf()],
        view: ViewOptions::default(),
        host: host.clone(),
    }
}

/// Polls the panel of the project until its gather has ended and its runtime card answers, and
/// returns the card's ID. `seq` is the number of the last request.
pub(super) fn answering_card(
    engine: &DevicesEngine,
    folder: &Path,
    project: &Path,
    host: &HostFacts,
    seq: &mut u64,
) -> String {
    *seq += 1;
    let _ = engine.view(project_view(*seq, GatherMode::Now, folder, project, host));
    let until = Instant::now() + SLACK;
    loop {
        *seq += 1;
        let shown = engine
            .view(project_view(
                *seq,
                GatherMode::Cached,
                folder,
                project,
                host,
            ))
            .view
            .expect("the panel shows the project");
        let card = shown
            .computers
            .iter()
            .flat_map(|computer| &computer.runtimes)
            .find(|item| item.answers)
            .map(|item| item.id.as_str().to_owned());
        let gathered = !engine.gathering("dc-test");
        if let Some(id) = card.filter(|_| gathered) {
            return id;
        }
        assert!(Instant::now() < until, "the runtime's card answers");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Polls the panel of the project until a view delivers results of slow actions, and returns those
/// results with that view's `next_refresh_ms`. `seq` is the number of the last request.
fn late_results(
    engine: &DevicesEngine,
    folder: &Path,
    project: &Path,
    host: &HostFacts,
    seq: &mut u64,
) -> (Vec<OperationDone>, u64) {
    let until = Instant::now() + SLACK;
    loop {
        *seq += 1;
        let polled = engine.view(project_view(
            *seq,
            GatherMode::Cached,
            folder,
            project,
            host,
        ));
        assert!(
            polled.error.is_none(),
            "the panel answered {:?}",
            polled.error
        );
        if !polled.operations_done.is_empty() {
            return (polled.operations_done, polled.next_refresh_ms);
        }
        assert!(Instant::now() < until, "the save's result arrives");
        thread::sleep(Duration::from_millis(5));
    }
}

/// The request that saves a Modbus TCP connection to the runtime `id` of the project `project`.
fn modbus_save(id: &str, project: &Path, host: &HostFacts) -> ActRequest {
    let mut values = Map::new();
    values.insert("address".to_owned(), json!("10.0.0.9:502"));
    values.insert("unit_id".to_owned(), json!(1));
    ActRequest {
        wait: false,
        session: "dc-test".to_owned(),
        op: ActOp {
            action: "connection.save".to_owned(),
            payload: json!({
                "form": format!("modbus_tcp@{id}"),
                "protocol": "modbus_tcp",
                "runtime": id,
            }),
        },
        values,
        project: Some(project.to_path_buf()),
        host: host.clone(),
    }
}

#[test]
fn a_late_save_closes_its_form() {
    // Design §1.4.1 and specification 25 §5.15: an action that runs past the wait answers `pending`,
    // and its final reply arrives once, in a later view, with the fields of an on-time reply that the
    // panel acts on: the notice, the effects, `close_pane`, `refresh` and `form`. The save is slow
    // work of about 2.4 seconds: the runtime keeps its connection alive meanwhile. A wrong
    // implementation drops `close_pane`, so the form of a save that runs past the wait stays open.
    // It drops the refresh too, so the panel keeps the state from before the save.
    let runtime = FakeRuntime::start(
        Script::running()
            .answer("comm.schema", Reply::Refuse("unsupported_request"))
            .trickled("comm.apply", Duration::from_millis(400), 6),
    );
    let folder = TempFolder::new("late-save");
    folder.write(
        "cell/runtime.toml",
        &runtime_toml("cell", &runtime.endpoint, Some("token-1")),
    );
    let project = folder.join("cell");
    let host = online(&runtime.endpoint);
    let engine = DevicesEngine::new();
    let mut seq = 0_u64;
    let id = answering_card(&engine, &folder.path, &project, &host, &mut seq);
    let statuses = runtime.count("status");

    let started = Instant::now();
    let reply = engine.act(&modbus_save(&id, &project, &host));
    let waited = started.elapsed();
    assert!(
        waited < ANSWERED_BEFORE,
        "the save answered before its slow work: {waited:?}"
    );
    let pending = reply
        .pending
        .clone()
        .expect("a save that runs past the wait answers pending");
    assert_eq!(
        reply.refresh,
        Refresh::Soon,
        "the pending answer asks for a soon refresh"
    );

    let (delivered, refresh_ms) = late_results(&engine, &folder.path, &project, &host, &mut seq);
    assert!(
        started.elapsed() >= SLOW_WORK,
        "the result arrives after the save's slow work: {:?}",
        started.elapsed()
    );
    assert_eq!(delivered.len(), 1, "the save's result arrives once");
    let done = &delivered[0];
    assert_eq!(
        done.operation, pending.operation,
        "the result answers the operation that was announced"
    );
    assert!(
        done.close_pane,
        "the pane of the save closes, as an on-time save closes it"
    );
    assert_eq!(done.refresh, Refresh::Now, "the save asks for a refresh");
    assert_eq!(
        refresh_ms, 0,
        "the view that delivers the result asks the extension to poll at once"
    );
    let saved = done.effects.iter().find_map(|effect| match effect {
        HostEffect::Select { item } => Some(format!("inspector:{}", item.as_str())),
        _ => None,
    });
    assert_eq!(
        done.notice.as_ref().map(|notice| notice.pane.as_str()),
        saved.as_deref(),
        "the notice stands in the panel of what was saved"
    );
    assert_eq!(
        done.notice.as_ref().map(|notice| notice.tone),
        Some(Tone::Ok),
        "the save was applied"
    );

    // The refresh gathers the new state, which asks the runtime for its status again.
    let until = Instant::now() + SLACK;
    while runtime.count("status") <= statuses {
        assert!(
            Instant::now() < until,
            "the refresh asks the runtime for its status again"
        );
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        runtime.count("comm.apply"),
        1,
        "the save wrote to the runtime once"
    );
}
