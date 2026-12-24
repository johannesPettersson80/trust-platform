//! A chip's link that one program holds and lends (specification 34, PORT-05, "The client: a link
//! that another program holds"), against chips that serve one connection at a time.

use std::cell::Cell;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::fake_chip::{self, reply_line};
use crate::lent_link::{borrowed, opened};
use crate::{ByteStream, ControlClient, ControlEndpoint, Lender};

/// The folder of the lent links of one test, removed when the test ends.
struct Links(PathBuf);

impl Links {
    fn new(test: &str) -> Self {
        Self(trust_test_support::unique_temp_path(&format!("lent-link-{test}")).join("links"))
    }

    /// The files in the folder.
    fn files(&self) -> Vec<PathBuf> {
        std::fs::read_dir(&self.0)
            .into_iter()
            .flatten()
            .map(|entry| entry.expect("an entry").path())
            .collect()
    }

    /// The one file in the folder as JSON.
    fn note(&self) -> Value {
        let files = self.files();
        assert_eq!(files.len(), 1, "{files:?}");
        serde_json::from_slice(&std::fs::read(&files[0]).expect("the file")).expect("JSON")
    }

    /// Connects to the port that the one file names.
    fn connect(&self) -> TcpStream {
        let port = self.note()["port"].as_u64().expect("a port");
        let port = u16::try_from(port).expect("a port");
        let stream = TcpStream::connect(("127.0.0.1", port)).expect("the lender listens");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("a wait");
        stream
    }
}

impl Drop for Links {
    fn drop(&mut self) {
        if let Some(folder) = self.0.parent() {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}

/// A chip on a network (PORT-06) that serves one connection at a time. It answers each request on it
/// with the `auth` that the request carries, and every other connection's first request with
/// `server_busy`, and closes that one.
struct OneClientChip {
    endpoint: ControlEndpoint,
    /// The type and the `auth` of each request on the connection that it serves.
    served: Arc<Mutex<Vec<(Value, Value)>>>,
}

impl OneClientChip {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind a local port");
        let address = listener.local_addr().expect("local address");
        let served = Arc::new(Mutex::new(Vec::new()));
        let requests = Arc::clone(&served);
        let held = Arc::new(AtomicBool::new(false));
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { return };
                let (requests, held) = (Arc::clone(&requests), Arc::clone(&held));
                let first = !held.swap(true, Ordering::SeqCst);
                std::thread::spawn(move || {
                    let mut writer = stream.try_clone().expect("clone the connection");
                    for line in BufReader::new(stream).lines() {
                        let Ok(line) = line else { break };
                        let request: Value = serde_json::from_str(&line).expect("a request");
                        let id = &request["id"];
                        if !first {
                            let busy = json!({"id": id, "ok": false, "error": "server busy",
                                "error_code": "server_busy"});
                            let _ = writeln!(writer, "{busy}");
                            return;
                        }
                        requests
                            .lock()
                            .expect("the requests")
                            .push((request["type"].clone(), request["auth"].clone()));
                        let answer =
                            json!({"id": id, "ok": true, "result": {"auth": request["auth"]}});
                        if writeln!(writer, "{answer}").is_err() {
                            break;
                        }
                    }
                    held.store(false, Ordering::SeqCst);
                });
            }
        });
        Self {
            endpoint: ControlEndpoint::Tcp(address.to_string()),
            served,
        }
    }
}

/// Lends the connection `own` to `endpoint` through a file in `links`.
fn lend(links: &Links, endpoint: &ControlEndpoint, own: &Arc<Mutex<ControlClient>>) -> Lender {
    let own = Arc::clone(own);
    Lender::start(&links.0, endpoint, move |request, _| {
        own.lock().expect("the connection").relay(request).ok()
    })
    .expect("a lender")
}

#[test]
fn a_program_reaches_a_chip_that_another_program_holds_through_that_program() {
    // The holder's own requests carry its token, those of the other program that program's, on the
    // one connection that the chip serves, and each answer comes back under the id that its asker
    // gave: 1 and 2. Wrong behaviour: `server_busy`, as a canvas got beside a debugger; an answer
    // under the holder's numbering, which the client refuses; or the holder's token on another
    // program's request, which would give that program the holder's rights.
    let chip = OneClientChip::start();
    let links = Links::new("borrower");
    let own = ControlClient::open_to_lend(&chip.endpoint, Some("own"), None).expect("the holder");
    let own = Arc::new(Mutex::new(own));
    let ask_as_holder = || {
        let status = own.lock().expect("the connection").request("status", None);
        assert_eq!(status, Ok(json!({"auth": "own"})));
    };
    ask_as_holder();
    let lender = lend(&links, &chip.endpoint, &own);
    let mut other =
        ControlClient::open_through(&chip.endpoint, Some("theirs"), None, Some(links.0.clone()))
            .expect("a connection");
    for (id, kind) in [(1, "status"), (2, "io.list")] {
        assert_eq!(
            other.send(&json!({"type": kind})),
            Ok(json!({"id": id, "ok": true, "result": {"auth": "theirs"}}))
        );
    }
    ask_as_holder();
    drop((other, lender));
    let expected = [
        ("status", "own"),
        ("status", "theirs"),
        ("io.list", "theirs"),
        ("status", "own"),
    ]
    .map(|(kind, auth)| (json!(kind), json!(auth)));
    assert_eq!(*chip.served.lock().expect("the requests"), expected);
}

#[test]
fn a_program_that_does_not_know_the_secret_gets_nothing() {
    // Another user of the computer can reach a loopback port. A connection whose first line is not
    // the first secret of the file, or does not come within one second, is closed without a word,
    // and none of its requests is sent on. Wrong behaviour: a request to the chip for anybody on the
    // computer.
    let links = Links::new("stranger");
    let asked = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&asked);
    let _lender = Lender::start(&links.0, &endpoint(), move |request, _| {
        counted.fetch_add(1, Ordering::SeqCst);
        Some(request.clone())
    })
    .expect("a lender");
    let answer = links.note()["answer"]
        .as_str()
        .expect("a secret")
        .to_owned();
    let request = r#"{"id":1,"type":"status"}"#;
    for first in [request, "wrong", &"0".repeat(64), &answer, ""] {
        let mut stream = links.connect();
        // The lender may have closed the connection already.
        let _ = write!(stream, "{first}\n{request}\n");
        assert_eq!(told_until_closed(&mut stream), "", "{first}");
    }
    let began = Instant::now();
    assert_eq!(told_until_closed(&mut links.connect()), "");
    let waited = began.elapsed();
    assert!(waited >= Duration::from_secs(1), "closed after {waited:?}");
    // One that says the secret a byte at a time, for six seconds, has one second too.
    let note = links.note();
    let secret = note["ask"].as_str().expect("a secret");
    let mut slow = links.connect();
    slow.set_nodelay(true).expect("each byte at once");
    let said = secret.bytes().take_while(|byte| {
        std::thread::sleep(Duration::from_millis(100));
        slow.write_all(&[*byte]).is_ok()
    });
    let said = said.count();
    assert!(said < 40, "it could say {said} bytes");
    assert_eq!(told_until_closed(&mut slow), "");
    assert_eq!(asked.load(Ordering::SeqCst), 0);
}

#[test]
fn a_request_whose_program_has_gone_is_not_sent() {
    // The request waits until the connection is free, behind an install for up to 190 seconds. A
    // program that has given up meanwhile has closed its connection and reported the request as
    // failed. Wrong behaviour: a `Start` that somebody saw fail starts the program minutes later.
    let links = Links::new("gone");
    let (free, turns) = std::sync::mpsc::channel();
    let turns = Mutex::new(turns);
    let _lender = Lender::start(&links.0, &endpoint(), move |request, still_waits| {
        turns.lock().expect("the turns").recv().ok()?;
        still_waits().then(|| request.clone())
    })
    .expect("a lender");
    let note = links.note();
    let first = note["ask"].as_str().expect("a secret");
    let second = note["answer"].as_str().expect("a secret");
    let request = r#"{"id":1,"type":"restart"}"#;
    for (gives_up, reply) in [(false, format!("{request}\n")), (true, String::new())] {
        let mut program = links.connect();
        write!(program, "{first}\n{request}\n").expect("the request");
        if gives_up {
            program
                .shutdown(std::net::Shutdown::Write)
                .expect("the program goes");
        }
        free.send(()).expect("its turn");
        let expected = format!("{second}\n{reply}");
        let mut told = vec![0; expected.len()];
        program.read_exact(&mut told).expect("what it is told");
        assert_eq!(String::from_utf8_lossy(&told), expected);
        if gives_up {
            assert_eq!(told_until_closed(&mut program), "");
        }
    }
}

/// What the other side says until it closes the connection.
fn told_until_closed(stream: &mut TcpStream) -> String {
    let mut told = String::new();
    if let Err(error) = stream.read_to_string(&mut told) {
        // A connection that is closed with unread bytes is reset.
        let open = matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut);
        assert!(!open, "the connection stays open");
    }
    told
}

/// The endpoint of a chip that no test asks.
fn endpoint() -> ControlEndpoint {
    ControlEndpoint::Tcp("192.0.2.1:9901".into())
}

#[test]
fn a_port_that_a_stranger_has_by_now_is_told_no_request() {
    // A debugger that was killed leaves its file, and any program can get its port afterwards. It
    // cannot give the second secret, so it is told the first one, which is worth nothing by now, and
    // nothing else. Wrong behaviour: a request with the chip's token sent to it.
    let links = Links::new("leftover");
    let killed = Lender::start(&links.0, &endpoint(), |_, _| None).expect("a lender");
    let file = links.files().remove(0);
    drop(killed);
    let stranger = TcpListener::bind("127.0.0.1:0").expect("bind a local port");
    let port = stranger.local_addr().expect("local address").port();
    let (ask, answer) = ("a".repeat(64), "b".repeat(64));
    let note = json!({"port": port, "ask": ask, "answer": answer});
    std::fs::write(&file, note.to_string()).expect("write the file");
    let told = std::thread::spawn(move || {
        let (mut stream, _) = stranger.accept().expect("the client connects");
        // The stranger can only repeat what it was told.
        let mut first = [0; 65];
        stream.read_exact(&mut first).expect("the first secret");
        stream.write_all(&first).expect("an answer");
        let mut more = String::new();
        // The client closes the connection, or resets it.
        let _ = stream.read_to_string(&mut more);
        (String::from_utf8(first.to_vec()).expect("text"), more)
    });
    let lent = borrowed(Some(&links.0), &endpoint(), Duration::from_secs(5));
    assert!(lent.is_none(), "a stranger's port is no lender");
    let (first, more) = told.join().expect("the stranger");
    assert_eq!((first.trim_end(), more.as_str()), (ask.as_str(), ""));
}

#[test]
fn the_file_is_its_users_alone_and_goes_with_the_lender() {
    // Only the user may read the file, which holds the secrets, and it goes when the lender ends,
    // with every connection to it. Wrong behaviour: a file that everybody on the computer can read,
    // or one that stays and sends each later program to a port at which nobody listens.
    let links = Links::new("file");
    let lender = Lender::start(&links.0, &endpoint(), |request, _| Some(request.clone()));
    let lender = lender.expect("a lender");
    let files = links.files();
    assert_eq!(files.len(), 1, "{files:?}");
    #[cfg(unix)]
    {
        use std::{os::unix::fs::PermissionsExt, path::Path};
        let mode = |path: &Path| std::fs::metadata(path).expect("there").permissions().mode();
        assert_eq!(mode(&files[0]) & 0o777, 0o600);
        assert_eq!(mode(&links.0) & 0o777, 0o700);
    }
    // The SHA-256 of `tcp://192.0.2.1:9901`, computed with hashlib.
    let name = files[0].file_name().and_then(|name| name.to_str());
    assert_eq!(
        name,
        Some("3d9b2caad0e7d7674f45e90821008aa1fe5987b947763ae3ff49e00c200bb119.json")
    );
    let note = links.note();
    let mut open = links.connect();
    let first = note["ask"].as_str().expect("a secret");
    writeln!(open, "{first}").expect("the first secret");
    // Its answer shows that the lender serves the connection.
    let mut answer = String::new();
    let mut answers = BufReader::new(open.try_clone().expect("clone the connection"));
    answers.read_line(&mut answer).expect("the second secret");
    assert_eq!(json!(answer.trim_end()), note["answer"]);
    drop(lender);
    assert_eq!(links.files(), Vec::<PathBuf>::new());
    assert_eq!(told_until_closed(&mut open), "");
}

#[test]
fn a_lender_that_ends_leaves_the_file_of_the_one_after_it() {
    // A debugger that is stopped while the next one attaches ends after the next one wrote its file.
    // Wrong behaviour: the file of the new debugger removed, so that nobody reaches the chip.
    let links = Links::new("two");
    let named = |name: &'static str| {
        Lender::start(&links.0, &endpoint(), move |request, _| {
            Some(json!({"id": request["id"], "ok": true, "result": name}))
        })
        .expect("a lender")
    };
    let first = named("first");
    let _second = named("second");
    drop(first);
    let lent = borrowed(Some(&links.0), &endpoint(), Duration::from_secs(5)).expect("a lender");
    let mut client = ControlClient::with_stream(lent, None, None);
    assert_eq!(client.request("status", None), Ok(json!("second")));
}

#[test]
fn a_link_that_another_program_has_is_tried_again_until_it_is_free() {
    // A canvas that looks at a chip has its port for a moment. A debugger that attaches in that
    // moment tries again every 25 milliseconds, here three times, and gets it. A link that stays
    // held is an error once the wait is over, and one that fails for another reason fails at once.
    // Wrong behaviour: an attach that fails by chance.
    let tries = Cell::new(0);
    let busy_for = |times: i32, kind: ErrorKind, wait: Duration| {
        tries.set(0);
        let began = Instant::now();
        let link = opened(None, &endpoint(), wait, || {
            tries.set(tries.get() + 1);
            if tries.get() <= times {
                return Err(kind.into());
            }
            let (chip, _) = fake_chip::chip(None, reply_line);
            Ok(Box::new(chip) as Box<dyn ByteStream>)
        });
        (
            link.map(|_| ()).map_err(|error| error.kind()),
            tries.get(),
            began.elapsed(),
        )
    };
    // The wait is no part of what this proves: on a loaded machine one pause of 25 milliseconds has
    // lasted more than 175.
    let (link, count, took) = busy_for(3, ErrorKind::ResourceBusy, Duration::from_secs(60));
    assert_eq!((link, count), (Ok(()), 4));
    assert!(took >= Duration::from_millis(75), "{took:?}");
    let brief = Duration::from_millis(200);
    let (link, count, took) = busy_for(i32::MAX, ErrorKind::ResourceBusy, brief);
    assert_eq!(link, Err(ErrorKind::ResourceBusy));
    assert!((2..=8).contains(&count), "{count} times in {took:?}");
    assert!(took >= Duration::from_millis(150), "{took:?}");
    let (link, count, _) = busy_for(i32::MAX, ErrorKind::NotFound, brief);
    assert_eq!((link, count), (Err(ErrorKind::NotFound), 1));
}

#[cfg(target_os = "linux")]
#[test]
fn a_serial_port_that_another_program_has_is_reached_through_it_by_any_of_its_names() {
    // Linux refuses to open a serial port that another program has for itself. Without a lender the
    // client says so in those words when its wait is over. With one it asks there, also when the two
    // programs know the port by different names, as `/dev/ttyACM0` and its link under
    // `/dev/serial/by-id/`. A port that is not there is another error. Wrong behaviour: `No such
    // file or directory` for a port that is there, and a lender that is not found.
    use serialport::SerialPort;
    let (_chip, mut held) = serialport::TTYPort::pair().expect("a pseudo terminal");
    held.set_exclusive(true).expect("the port for itself");
    let name = held.name().expect("its name");
    let port = ControlEndpoint::Serial(name.clone());
    let links = Links::new("serial");
    let connect = |endpoint: &ControlEndpoint, wait: Duration| {
        ControlClient::connect_through(endpoint, Some("theirs"), wait, None, Some(links.0.clone()))
    };
    let brief = Duration::from_millis(100);
    let refused = connect(&port, brief).expect_err("nobody lends the port");
    assert_eq!(refused.io_kind(), Some(ErrorKind::ResourceBusy));
    assert_eq!(
        refused.to_string(),
        format!("cannot open the serial port {name}: another program uses it")
    );
    let missing = ControlEndpoint::Serial("/dev/lent-link-missing".into());
    let missing = connect(&missing, brief).expect_err("no such port");
    assert_eq!(missing.io_kind(), Some(ErrorKind::NotFound));

    std::fs::create_dir_all(&links.0).expect("a folder");
    let by_id = links.0.with_file_name("by-id");
    std::os::unix::fs::symlink(&name, &by_id).expect("another name of the port");
    let by_id = ControlEndpoint::Serial(by_id.to_str().expect("a path").into());
    let _lender = Lender::start(&links.0, &by_id, |request, _| {
        Some(json!({"id": request["id"], "ok": true, "result": request["auth"]}))
    })
    .expect("a lender");
    let mut client = connect(&port, Duration::from_secs(60)).expect("the lender's connection");
    assert_eq!(client.request("status", None), Ok(json!("theirs")));
}
