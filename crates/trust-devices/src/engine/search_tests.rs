//! The search that the user starts, and what this computer sees by itself (specification 25 §2; specification
//! 11, "One search"). No test searches a real network: this computer's search looks at a port of the test, and
//! what this computer sees by itself is pretended.

use std::net::TcpListener;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use trust_runtime::search::{SearchState, SourceId};

use super::looks::Seen;
use super::tests::{answering_card, online, SLACK};
use super::{
    lock, DevicesEngine, SearchCall, SearchChange, SearchOrigin, SearchReply, SearchVerb,
    TypedTargets, SEARCHING_REFRESH_MS,
};
use crate::fake_runtime::{FakeRuntime, Reply, Script};
use crate::found::samples;
use crate::request::{GatherMode, HostFacts, Token, ViewOptions, ViewRequest};
use crate::test_project::{runtime_toml, TempFolder};
use crate::view::types::{DevicesView, Shelf};

const SESSION: &str = "dc-test";

/// The panel of a project whose runtime answers.
struct Bench {
    engine: DevicesEngine,
    folder: TempFolder,
    project: PathBuf,
    host: HostFacts,
    seq: u64,
    /// The runtime's card.
    card: String,
}

impl Bench {
    fn beside(runtime: &FakeRuntime, label: &str) -> Self {
        let folder = TempFolder::new(label);
        folder.write(
            "cell/runtime.toml",
            &runtime_toml("cell", &runtime.endpoint, Some("token-1")),
        );
        let project = folder.join("cell");
        let engine = DevicesEngine::new();
        engine.looks.pretend(Seen::default());
        let mut host = online(&runtime.endpoint);
        host.tokens
            .insert(runtime.endpoint.clone(), Token::new("token-1"));
        let mut seq = 0;
        let card = answering_card(&engine, &folder.path, &project, &host, &mut seq);
        Self {
            engine,
            folder,
            project,
            host,
            seq,
            card,
        }
    }

    fn view(&mut self) -> (DevicesView, u64) {
        self.seq += 1;
        let reply = self.engine.view(ViewRequest {
            session: SESSION.to_owned(),
            seq: self.seq,
            gather: GatherMode::Cached,
            project: Some(self.project.clone()),
            workspace_folders: vec![self.folder.path.clone()],
            view: ViewOptions::default(),
            host: self.host.clone(),
        });
        (reply.view.expect("the panel's view"), reply.next_refresh_ms)
    }

    /// The shelf once it is as `holds` wants it.
    fn until(&mut self, what: &str, holds: impl Fn(&Shelf) -> bool) -> Shelf {
        let end = Instant::now() + SLACK;
        loop {
            let seen = self.view().0.shelf;
            if holds(&seen) {
                return seen;
            }
            assert!(Instant::now() < end, "{what}; the shelf is {seen:?}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn call(&self, call: SearchCall) -> SearchReply {
        self.engine.search(&SearchCall {
            session: SESSION.to_owned(),
            host: self.host.clone(),
            ..call
        })
    }

    fn start(&self, origin: SearchOrigin) -> SearchReply {
        self.call(SearchCall {
            origin,
            ..SearchCall::default()
        })
    }

    /// Starts a search inside the runtime.
    fn start_inside(&self) -> SearchReply {
        self.start(SearchOrigin::Runtime(self.card.clone()))
    }

    fn choose(&self, change: SearchChange) -> SearchReply {
        self.call(SearchCall {
            verb: SearchVerb::Choose,
            change: Some(change),
            ..SearchCall::default()
        })
    }

    /// The project's file of choices.
    fn choices(&self) -> String {
        std::fs::read_to_string(self.project.join(".trust-runtime/devices.toml"))
            .expect("the project's choices")
    }
}

fn asked(runtime: &FakeRuntime, kind: &str) -> Vec<Value> {
    runtime
        .requests()
        .into_iter()
        .filter(|request| request["type"] == kind)
        .map(|request| request["params"].clone())
        .collect()
}

fn found(state: &str, devices: Value) -> Reply {
    let mut answer = json!({
        "search_id": "s-7", "state": state, "elapsed_ms": 100, "deadline_ms": 10_000,
        "sources": [{ "id": "mqtt", "state": "found", "count": 1 }],
    });
    answer["devices"] = devices;
    Reply::Result(answer)
}

fn broker() -> Value {
    json!([samples::device(
        "dev:ip:10.0.0.5",
        &["10.0.0.5"],
        &[samples::mqtt("10.0.0.5:1883")]
    )])
}

/// A port of this computer that takes a connection and answers nothing, so that a search which asks it runs
/// until it is told to stop.
fn silent_port() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let address = listener.local_addr().expect("its address").to_string();
    thread::spawn(move || {
        let held: Vec<_> = listener.incoming().take_while(Result::is_ok).collect();
        drop(held);
    });
    address
}

/// Specification 25 §2: a search inside a runtime is asked of that runtime, with everything that it can reach
/// but its fieldbus, and what it finds appears while it runs, without another request of the panel. Catches a
/// search that disturbs a bus unasked, and one whose finds wait for its end.
#[test]
fn a_search_inside_a_runtime_fills_the_shelf() {
    let runtime = FakeRuntime::start(
        Script::running()
            .answer(
                "comm.search.start",
                Reply::Result(json!({ "search_id": "s-7" })),
            )
            .answer_in_turn(
                "comm.search.status",
                vec![found("running", broker()), found("done", broker())],
            ),
    );
    let mut bench = Bench::beside(&runtime, "search-inside");
    assert!(!bench.view().0.shelf.open, "nobody has searched");
    let started = Instant::now();
    assert_eq!(bench.start_inside(), SearchReply::default());
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "nothing waits for the runtime"
    );
    let (view, next) = bench.view();
    assert_eq!(view.shelf.summary.as_deref(), Some("Looking…"));
    assert_eq!(next, SEARCHING_REFRESH_MS, "finds appear as they are made");

    let shelf = bench.until("a find while it runs", |shelf| !shelf.cards.is_empty());
    assert_eq!(shelf.title, "Found by the runtime cell");
    assert_eq!(shelf.cards[0].title, "MQTT broker");
    let done = bench.until("the end", |shelf| shelf.progress.is_none());
    assert_eq!(done.summary.as_deref(), Some("1 new"));

    let starts = asked(&runtime, "comm.search.start");
    assert_eq!(starts.len(), 1);
    assert_eq!(starts[0]["origin"], "runtime");
    assert_eq!(starts[0]["confirm_fieldbus_scan"], false);
    let kinds: Vec<&str> = starts[0]["only"]
        .as_array()
        .expect("the kinds")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(kinds.contains(&"gpio") && kinds.contains(&"modbus_tcp"));
    assert!(!kinds.contains(&"ethercat") && !kinds.contains(&"computer"));
}

/// Specification 25 §2: the shelf says why a runtime cannot search, and what to do. Catches a search that
/// looks as if there were nothing to find.
#[test]
fn the_shelf_says_why_a_runtime_cannot_search() {
    let says = |label: &str, reply: Reply| {
        let runtime = FakeRuntime::start(Script::running().answer("comm.search.start", reply));
        let mut bench = Bench::beside(&runtime, label);
        assert_eq!(bench.start_inside(), SearchReply::default());
        let shelf = bench.until("a reason", |shelf| shelf.error_text.is_some());
        assert!(shelf.open && shelf.cards.is_empty() && shelf.empty_text.is_none());
        shelf.error_text.unwrap_or_default()
    };
    assert_eq!(
        says("search-token", Reply::Refuse("invalid_auth_token")),
        "The runtime cell wants its access token before it searches. Select it and enter the token."
    );
    assert_eq!(
        says(
            "search-old",
            Reply::Raw(r#"{"id":1,"ok":false,"error":"unsupported request 'comm.search.start'"}"#)
        ),
        "The runtime cell has a truST version that cannot search yet. Update it first."
    );
    assert_eq!(
        says("search-busy", Reply::Refuse("search_busy")),
        "The runtime cell does not search: search busy"
    );
}

/// The user stops a search and keeps what it found; closing the shelf forgets it; both end it in the runtime
/// too. Catches a search that goes on in a runtime which nobody looks at.
#[test]
fn a_search_ends_when_the_user_says_so() {
    let runtime = FakeRuntime::start(
        Script::running()
            .answer(
                "comm.search.start",
                Reply::Result(json!({ "search_id": "s-7" })),
            )
            .answer_in_turn(
                "comm.search.status",
                vec![found("running", broker()), found("cancelled", broker())],
            )
            .answer(
                "comm.search.cancel",
                Reply::Result(json!({ "state": "cancelled" })),
            ),
    );
    let mut bench = Bench::beside(&runtime, "search-ends");
    let _ = bench.start_inside();
    bench.until("a find", |shelf| !shelf.cards.is_empty());
    let verb = |verb| SearchCall {
        verb,
        ..SearchCall::default()
    };
    assert_eq!(bench.call(verb(SearchVerb::Cancel)), SearchReply::default());
    let shelf = bench.until("the end", |shelf| shelf.progress.is_none());
    assert_eq!(shelf.cards.len(), 1, "what it found stays");
    assert_eq!(
        asked(&runtime, "comm.search.cancel"),
        [json!({ "search_id": "s-7" })]
    );

    assert_eq!(bench.call(verb(SearchVerb::Close)), SearchReply::default());
    assert!(!bench.view().0.shelf.open);

    let _ = bench.start_inside();
    let end = Instant::now() + SLACK;
    while asked(&runtime, "comm.search.start").len() < 2 {
        assert!(Instant::now() < end, "the second search starts");
        thread::sleep(Duration::from_millis(5));
    }
    let _ = bench.engine.close(SESSION);
    while asked(&runtime, "comm.search.cancel").len() < 2 {
        assert!(Instant::now() < end, "closing the panel ends its search");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Specification 11, "One search": this computer searches in this process, and stops when it is told to.
/// Catches a search of this computer that needs a runtime.
#[test]
fn this_computer_searches_by_itself() {
    let engine = DevicesEngine::new();
    engine.looks.pretend(Seen::default());
    let now = Instant::now();
    // The test looks at its own port and nowhere else.
    lock(&engine.panel(SESSION, now)).choices.kinds = Some(vec!["modbus_tcp".to_owned()]);
    let call = |verb: SearchVerb| SearchCall {
        session: SESSION.to_owned(),
        verb,
        targets: TypedTargets {
            hosts: silent_port(),
            ..TypedTargets::default()
        },
        ..SearchCall::default()
    };
    let stands = || {
        let panel = engine.panel(SESSION, now);
        let mut panel = lock(&panel);
        let asked = panel
            .asked
            .as_mut()
            .map(|asked| asked.stands(&engine.searches));
        asked.map(|asked| (asked.status.state, asked.status.searched()))
    };
    assert_eq!(stands(), None);
    assert_eq!(
        engine.search(&call(SearchVerb::Start)),
        SearchReply::default()
    );
    assert_eq!(
        stands(),
        Some((SearchState::Running, vec![SourceId::ModbusTcp]))
    );
    assert_eq!(
        engine.search(&call(SearchVerb::Cancel)),
        SearchReply::default()
    );
    let end = Instant::now() + SLACK;
    while stands().is_some_and(|(state, _)| state == SearchState::Running) {
        assert!(Instant::now() < end, "the search ends");
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        stands().map(|(state, _)| state),
        Some(SearchState::Cancelled)
    );
}

/// Specification 25 §2: an address may be a name or a number, alone or with others; what is none is refused
/// beside the field, and no search starts. Catches a typing mistake that ends in an empty result.
#[test]
fn a_typed_address_is_checked_before_the_search() {
    let runtime = FakeRuntime::start(Script::running().answer(
        "comm.search.start",
        Reply::Result(json!({ "search_id": "s-7" })),
    ));
    let bench = Bench::beside(&runtime, "search-typed");
    let start = |hosts: &str, cidr: &str| {
        bench.call(SearchCall {
            origin: SearchOrigin::Runtime(bench.card.clone()),
            targets: TypedTargets {
                hosts: hosts.to_owned(),
                cidr: cidr.to_owned(),
            },
            ..SearchCall::default()
        })
    };
    let code = |reply: &SearchReply| reply.error.as_ref().map(|error| error.code.clone());
    let refused = start("192.168.0.10:99999", "");
    assert_eq!(code(&refused).as_deref(), Some("invalid_address"));
    assert!(refused
        .error
        .is_some_and(|error| error.message.contains("192.168.0.10:99999")));
    assert_eq!(
        code(&start("", "192.168.0.0/8")).as_deref(),
        Some("invalid_network")
    );
    assert_eq!(asked(&runtime, "comm.search.start").len(), 0);

    assert_eq!(
        code(&start(
            " plc.local:502, 10.0.0.5;10.0.0.6 ",
            " 10.0.0.0/24 "
        )),
        None
    );
    let end = Instant::now() + SLACK;
    while asked(&runtime, "comm.search.start").is_empty() {
        assert!(Instant::now() < end, "the search starts");
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        asked(&runtime, "comm.search.start")[0]["targets"],
        json!({ "hosts": ["plc.local:502", "10.0.0.5", "10.0.0.6"], "cidr": "10.0.0.0/24" })
    );
}

/// Specification 25 §2: the project remembers which kinds it looks for and what it ignores, in its own file,
/// and changes nothing else there. A fieldbus is searched only with the user's confirmation, also when it is
/// ticked and when the search is repeated. Catches a repeated search that reads a bus again without asking.
#[test]
fn the_project_remembers_the_choices() {
    let runtime = FakeRuntime::start(
        Script::running()
            .answer(
                "comm.search.start",
                Reply::Result(json!({ "search_id": "s-7" })),
            )
            .answer("comm.search.status", found("done", json!([]))),
    );
    let bench = Bench::beside(&runtime, "search-choices");
    bench.folder.write(
        "cell/.trust-runtime/devices.toml",
        "# Our choices\n[discover]\nprotocols = [\"mqtt\"]\n\n[[computers]]\naddress = \"192.168.1.30\"\n",
    );
    let select = |source: &str, checked: bool| {
        bench.choose(SearchChange::Select {
            source: source.to_owned(),
            checked,
        })
    };
    assert_eq!(select("ethercat", true), SearchReply::default());
    let ignore = bench.choose(SearchChange::Ignore {
        device: "dev:ip:10.0.0.9".to_owned(),
        ignored: true,
    });
    assert_eq!(ignore, SearchReply::default());
    let text = bench.choices();
    assert!(text.starts_with("# Our choices\n"), "{text}");
    assert!(
        text.contains("[[computers]]\naddress = \"192.168.1.30\""),
        "{text}"
    );
    assert!(
        text.contains("\"mqtt\"") && text.contains("\"ethercat\""),
        "{text}"
    );
    assert!(text.contains("dev:ip:10.0.0.9"), "{text}");

    let kinds = |count: usize| {
        let end = Instant::now() + SLACK;
        while asked(&runtime, "comm.search.start").len() < count {
            assert!(Instant::now() < end, "search {count} starts");
            thread::sleep(Duration::from_millis(5));
        }
        let start = asked(&runtime, "comm.search.start")[count - 1].clone();
        (
            start["only"].clone(),
            start["confirm_fieldbus_scan"].clone(),
        )
    };
    let _ = bench.start_inside();
    assert_eq!(kinds(1), (json!(["mqtt"]), json!(false)));
    let _ = bench.call(SearchCall {
        origin: SearchOrigin::Runtime(bench.card.clone()),
        confirm_fieldbus_scan: true,
        ..SearchCall::default()
    });
    assert_eq!(kinds(2), (json!(["mqtt", "ethercat"]), json!(true)));
    let again = |confirm_fieldbus_scan| {
        bench.call(SearchCall {
            verb: SearchVerb::Again,
            confirm_fieldbus_scan,
            ..SearchCall::default()
        })
    };
    let _ = again(true);
    assert_eq!(kinds(3).1, json!(true));
    let _ = again(false);
    assert_eq!(kinds(4), (json!(["mqtt"]), json!(false)));
}

/// `Ignore` needs a project that remembers it; a tick lasts as long as the panel without one. Catches a
/// choice that is lost without a word.
#[test]
fn a_choice_without_a_project_is_refused_or_kept_by_the_panel() {
    let engine = DevicesEngine::new();
    let choose = |change: SearchChange| {
        engine.search(&SearchCall {
            session: SESSION.to_owned(),
            verb: SearchVerb::Choose,
            change: Some(change),
            ..SearchCall::default()
        })
    };
    let refused = choose(SearchChange::Ignore {
        device: "dev:x".to_owned(),
        ignored: true,
    });
    assert_eq!(
        refused.error.map(|error| error.code).as_deref(),
        Some("no_project")
    );
    let kept = choose(SearchChange::Select {
        source: "mqtt".to_owned(),
        checked: false,
    });
    assert_eq!(kept, SearchReply::default());
    let kinds = lock(&engine.panel(SESSION, Instant::now()))
        .search_choices()
        .kinds
        .expect("the kinds");
    assert!(!kinds.contains(&"mqtt".to_owned()));
    assert!(kinds.contains(&"trust_runtime".to_owned()));
    assert!(
        !kinds.contains(&"ethercat".to_owned()),
        "nobody ticked the bus"
    );
}

/// Specification 25 §2: what announces itself appears on the shelf without a search, and only for a panel that
/// asks to look around: a test, a script or a hidden panel never searches a network. Catches a look at the
/// network that nobody wanted.
#[test]
fn this_computer_looks_around_only_for_a_panel_that_shows_it() {
    let runtime = FakeRuntime::start(Script::running());
    let mut bench = Bench::beside(&runtime, "look-around");
    bench.engine.looks.pretend(Seen {
        devices: vec![samples::device(
            "dev:ip:192.168.50.21",
            &["192.168.50.21"],
            &[samples::runtime("Press line", "rt-press", None)],
        )],
        own: Vec::new(),
    });
    assert!(!bench.view().0.shelf.open);
    bench.seq += 1;
    let mut request = ViewRequest {
        session: SESSION.to_owned(),
        seq: bench.seq,
        gather: GatherMode::Cached,
        project: Some(bench.project.clone()),
        workspace_folders: vec![bench.folder.path.clone()],
        view: ViewOptions {
            look_around: true,
            ..ViewOptions::default()
        },
        host: bench.host.clone(),
    };
    let shelf = |request: &ViewRequest| {
        let view = bench.engine.view(request.clone()).view.expect("a view");
        view.shelf
    };
    let shown = shelf(&request);
    assert_eq!(shown.cards[0].title, "Press line");
    request.seq += 1;
    request.view.dismissed = vec!["dev:ip:192.168.50.21".to_owned()];
    assert!(!shelf(&request).open, "put aside is put aside");
}

/// Every request that the shelf and the options offer is one that the engine understands. Catches a button
/// whose request the server refuses.
#[test]
fn the_engine_understands_every_request_that_a_view_offers() {
    fn requests(value: &Value, into: &mut Vec<Value>) {
        match value {
            Value::Object(fields) => {
                if fields.get("kind") == Some(&json!("search"))
                    && let Some(request) = fields.get("request")
                {
                    into.push(request.clone());
                }
                fields.values().for_each(|value| requests(value, into));
            }
            Value::Array(items) => items.iter().for_each(|value| requests(value, into)),
            _ => {}
        }
    }
    let runtime = FakeRuntime::start(
        Script::running()
            .answer(
                "comm.search.start",
                Reply::Result(json!({ "search_id": "s-7" })),
            )
            .answer("comm.search.status", found("done", broker())),
    );
    let mut bench = Bench::beside(&runtime, "search-requests");
    let _ = bench.start_inside();
    bench.until("a find", |shelf| !shelf.cards.is_empty());
    bench.seq += 1;
    let view = bench.engine.view(ViewRequest {
        session: SESSION.to_owned(),
        seq: bench.seq,
        gather: GatherMode::Cached,
        project: Some(bench.project.clone()),
        workspace_folders: vec![bench.folder.path.clone()],
        view: ViewOptions {
            search_options: true,
            ..ViewOptions::default()
        },
        host: bench.host.clone(),
    });
    let mut offered = Vec::new();
    requests(&serde_json::to_value(&view).expect("JSON"), &mut offered);
    assert!(
        offered.len() > 12,
        "the ticks, the places and the buttons: {offered:?}"
    );
    for request in offered {
        let mut call = request.clone();
        call["session"] = json!(SESSION);
        if let Err(error) = serde_json::from_value::<SearchCall>(call) {
            panic!("{request} is not understood: {error}");
        }
    }
}
