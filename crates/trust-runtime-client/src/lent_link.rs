//! A chip's link that one program holds (specification 34, PORT-05, "The client: a link that another
//! program holds"). A chip serves one client at a time, and a debugger keeps its connection, so it
//! lends it: a [`Lender`] sends the requests of truST's other programs of its user on it, and a
//! client asks there when it finds the chip held.

use std::fmt;
use std::fs;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::long_reply::sha256_hex;
use crate::{
    data_folder, serial_access, tls, ByteStream, ControlEndpoint, LOCAL_CONNECT_WAIT, REMOTE_WAIT,
    RESPONSE_LINE_LIMIT,
};

/// How long a client waits before it tries a serial port again that another program has: one that
/// only asks something gives it back at once.
const TRY_AGAIN: Duration = Duration::from_millis(25);

/// How long a borrower has to say the first secret.
const SECRET_WAIT: Duration = Duration::from_secs(1);

/// How often a lender that waits for a line looks whether it has ended.
const LOOK: Duration = Duration::from_millis(200);

/// Sends another program's request on the lent connection and returns the runtime's response, or
/// none. The second argument says whether that program still waits.
type Relay = dyn Fn(&Value, &dyn Fn() -> bool) -> Option<Value> + Send + Sync;

/// What the file of a lent link holds.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Note {
    /// The lender's port at the loopback address.
    port: u16,
    /// What a borrower says first.
    ask: String,
    /// What the lender answers, which shows that it wrote the file.
    answer: String,
}

/// Lends the connection that this program keeps to a runtime, until it is dropped.
pub struct Lender {
    file: PathBuf,
    note: Note,
    ended: Arc<AtomicBool>,
    accepting: Option<JoinHandle<()>>,
}

impl fmt::Debug for Lender {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Lender")
            .field("file", &self.file)
            .finish_non_exhaustive()
    }
}

impl Lender {
    /// The folder with the files of the links that programs of this user lend.
    #[must_use]
    pub fn folder() -> Option<PathBuf> {
        data_folder().map(|folder| folder.join("links"))
    }

    /// Lends the connection to `endpoint` through a file in `folder`. `relay` sends a request of
    /// another program on the connection and returns the runtime's response
    /// ([`ControlClient::relay`](crate::ControlClient::relay)), or none when the exchange failed,
    /// which ends the other program's connection. When the connection is free for the request, it
    /// asks its second argument whether that program still waits, and sends nothing when it does not.
    ///
    /// # Errors
    /// No port or no secret can be had, or the file cannot be written.
    pub fn start(
        folder: &Path,
        endpoint: &ControlEndpoint,
        relay: impl Fn(&Value, &dyn Fn() -> bool) -> Option<Value> + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let note = Note {
            port: listener.local_addr()?.port(),
            ask: tls::random_hex()?,
            answer: tls::random_hex()?,
        };
        let file = file_of(folder, endpoint);
        write_for_the_user_only(&file, serde_json::to_string(&note)?.as_bytes())?;
        let ended = Arc::new(AtomicBool::new(false));
        let relay: Arc<Relay> = Arc::new(relay);
        let accepting = thread::spawn({
            let (note, ended) = (note.clone(), Arc::clone(&ended));
            move || accept(&listener, &note, &relay, &ended)
        });
        Ok(Self {
            file,
            note,
            ended,
            accepting: Some(accepting),
        })
    }
}

impl Drop for Lender {
    fn drop(&mut self) {
        // Another program may lend the link by now: its file stays.
        if read_note(&self.file).as_ref() == Some(&self.note) {
            let _ = fs::remove_file(&self.file);
        }
        self.ended.store(true, Ordering::Relaxed);
        // A connection ends the wait for the next borrower. Without one the thread stays until the
        // next borrower comes or the program ends.
        let woken = TcpStream::connect((Ipv4Addr::LOCALHOST, self.note.port));
        if let (Ok(_), Some(accepting)) = (woken, self.accepting.take()) {
            let _ = accepting.join();
        }
    }
}

/// Serves each program that connects, on a thread of its own, until the lender has ended.
fn accept(listener: &TcpListener, note: &Note, relay: &Arc<Relay>, ended: &Arc<AtomicBool>) {
    for borrower in listener.incoming() {
        if ended.load(Ordering::Relaxed) {
            return;
        }
        let Ok(borrower) = borrower else {
            thread::sleep(TRY_AGAIN);
            continue;
        };
        let (note, relay, ended) = (note.clone(), Arc::clone(relay), Arc::clone(ended));
        thread::spawn(move || {
            // It ends with the borrower, with the lender, or with an exchange that failed.
            let _ = serve(borrower, &note, &*relay, &ended);
        });
    }
}

/// Answers the requests of one program that says the first secret first.
fn serve(borrower: TcpStream, note: &Note, relay: &Relay, ended: &AtomicBool) -> Option<()> {
    borrower.set_nodelay(true).ok()?;
    borrower.set_read_timeout(Some(LOOK)).ok()?;
    borrower.set_write_timeout(Some(REMOTE_WAIT)).ok()?;
    let mut writer = borrower.try_clone().ok()?;
    let mut reader = BufReader::new(borrower);
    let until = Instant::now() + SECRET_WAIT;
    let first = line(&mut reader, note.ask.len(), Some(until), ended)?;
    // By their sums, so that the time that the comparison takes tells nothing about the secret.
    if sha256_hex(&first) != sha256_hex(note.ask.as_bytes()) {
        return None;
    }
    let mut say = |text: &str| writer.write_all(format!("{text}\n").as_bytes()).ok();
    say(&note.answer)?;
    loop {
        let request = line(&mut reader, RESPONSE_LINE_LIMIT, None, ended)?;
        let request = serde_json::from_slice(&request).ok()?;
        let answer = relay(&request, &|| is_open(reader.get_ref()))?;
        say(&answer.to_string())?;
    }
}

/// Whether the program at the other end of the connection has not closed it.
fn is_open(borrower: &TcpStream) -> bool {
    let next = borrower
        .set_nonblocking(true)
        .and_then(|()| borrower.peek(&mut [0]));
    let open = match next {
        Ok(bytes) => bytes > 0,
        Err(error) => error.kind() == ErrorKind::WouldBlock,
    };
    borrower.set_nonblocking(false).is_ok() && open
}

/// The next line without its line end. None when the program has gone, when its line is longer than
/// `limit` bytes or is not there at `until`, and when the lender has ended.
fn line(
    reader: &mut BufReader<TcpStream>,
    limit: usize,
    until: Option<Instant>,
    ended: &AtomicBool,
) -> Option<Vec<u8>> {
    let mut line = Vec::new();
    loop {
        let (taken, whole) = match reader.fill_buf() {
            Ok([]) => return None,
            Ok(bytes) => {
                let end = bytes.iter().position(|byte| *byte == b'\n');
                line.extend_from_slice(&bytes[..end.unwrap_or(bytes.len())]);
                (end.map_or(bytes.len(), |end| end + 1), end.is_some())
            }
            Err(error)
                if matches!(
                    error.kind(),
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                ) =>
            {
                (0, false)
            }
            Err(_) => return None,
        };
        reader.consume(taken);
        if line.len() > limit {
            return None;
        }
        if whole {
            return Some(line);
        }
        if ended.load(Ordering::Relaxed) || until.is_some_and(|until| Instant::now() >= until) {
            return None;
        }
    }
}

/// Opens the link to `endpoint` with `open`. While another program has it, the connection of the
/// program that lends it through a file in `folder`, when there is one, else the link itself as
/// soon as it is free, until `wait` runs out.
pub(crate) fn opened(
    folder: Option<&Path>,
    endpoint: &ControlEndpoint,
    wait: Duration,
    open: impl Fn() -> io::Result<Box<dyn ByteStream>>,
) -> io::Result<Box<dyn ByteStream>> {
    let began = Instant::now();
    loop {
        let held = match open() {
            Err(error) if error.kind() == ErrorKind::ResourceBusy => error,
            opened => return opened,
        };
        if let Some(lent) = borrowed(folder, endpoint, wait) {
            return Ok(lent);
        }
        if began.elapsed().saturating_add(TRY_AGAIN) >= wait {
            return Err(held);
        }
        thread::sleep(TRY_AGAIN);
    }
}

/// A connection to the program that lends its link to `endpoint` through a file in `folder`, when
/// one does. Each read and write on it waits at most `wait`.
pub(crate) fn borrowed(
    folder: Option<&Path>,
    endpoint: &ControlEndpoint,
    wait: Duration,
) -> Option<Box<dyn ByteStream>> {
    let note = read_note(&file_of(folder?, endpoint))?;
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, note.port));
    let brief = wait.min(LOCAL_CONNECT_WAIT);
    let mut lender = TcpStream::connect_timeout(&address, brief).ok()?;
    lender.set_nodelay(true).ok()?;
    lender.set_timeout(brief).ok()?;
    lender
        .write_all(format!("{}\n", note.ask).as_bytes())
        .ok()?;
    let wanted = format!("{}\n", note.answer).into_bytes();
    let mut answer = vec![0; wanted.len()];
    lender.read_exact(&mut answer).ok()?;
    if answer != wanted {
        return None;
    }
    lender.set_timeout(wait).ok()?;
    Some(Box::new(lender))
}

/// The file in `folder` that says where the link to `endpoint` is lent. A serial port has one name
/// there, whichever of its names a program was given.
fn file_of(folder: &Path, endpoint: &ControlEndpoint) -> PathBuf {
    let name = match endpoint {
        ControlEndpoint::Serial(port) => format!("serial://{}", serial_access::one_name(port)),
        endpoint => endpoint.to_string(),
    };
    folder.join(format!("{}.json", sha256_hex(name.as_bytes())))
}

fn read_note(file: &Path) -> Option<Note> {
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

/// Writes `file` whole, as one that only the user may read. truST's data folder is the user's own
/// on Windows, which has no such mode.
fn write_for_the_user_only(file: &Path, text: &[u8]) -> io::Result<()> {
    let mut folder = fs::DirBuilder::new();
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        folder.mode(0o700);
        options.mode(0o600);
    }
    if let Some(parent) = file.parent() {
        folder.recursive(true).create(parent)?;
    }
    let partial = file.with_extension(format!("{}.part", std::process::id()));
    let _ = fs::remove_file(&partial);
    options
        .write(true)
        .create_new(true)
        .open(&partial)?
        .write_all(text)?;
    fs::rename(&partial, file).inspect_err(|_| {
        let _ = fs::remove_file(&partial);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Specification 34 PORT-05, "The lender". Wrong behaviour: a program that never ends its line
    /// fills the memory of the debugger.
    #[test]
    fn a_line_longer_than_its_limit_is_none() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        let address = listener.local_addr().expect("its address");
        let mut writer = TcpStream::connect(address).expect("a connection");
        let mut reader = BufReader::new(listener.accept().expect("a connection").0);
        writer.write_all(b"1234\n12345\n").expect("two lines");
        let ended = AtomicBool::new(false);
        let mut next = || line(&mut reader, 4, None, &ended);
        assert_eq!(next(), Some(b"1234".to_vec()));
        assert_eq!(next(), None);
    }
}
