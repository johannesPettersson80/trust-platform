//! The SSE reader of OIP's `/v1/stream` (specification 25 §6.11): the hello event, values, state,
//! missing and forced names. Observations exist only while the stream's hello names the expected
//! module; a new hello, a disconnect and any malformed event clear them, so no stale value stays.

use std::collections::BTreeMap;
use std::io::{self, BufRead, BufReader, Read};

use serde_json::Value;

use super::{Hello, LiveLinkError, ProgramIdentity, State};

// A snapshot can fill all 5,000 names with text. Each UTF-16 code unit in a name
// (1,000) or a value (32,767) can take six bytes in JSON. Allow separators, the
// envelope and other fields. This is a byte counter, never a buffer allocation.
const MAX_FIELD_BYTES: usize = 1024 * 1024;
const MAX_DATA_BYTES: usize =
    super::MAX_STREAM_NAMES * (6 * (1_000 + 32_767) + 8) + MAX_FIELD_BYTES;

/// What the stream has shown: its latest hello and the events after it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Observations {
    /// The stream's current hello.
    pub hello: Option<Hello>,
    /// The latest values, by name.
    pub values: BTreeMap<String, Value>,
    /// The simulation time of the latest values.
    pub time: Option<f64>,
    /// The scan of the latest values.
    pub scan: Option<u64>,
    /// The latest state.
    pub state: Option<State>,
    /// The names that are missing.
    pub missing: Vec<String>,
    /// The names that are forced.
    pub forced: Vec<String>,
}

/// One event of the stream.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The stream's hello, after it was checked against the expected module.
    Hello(Hello),
    /// One scan's values.
    Values {
        /// The simulation time.
        time: f64,
        /// The scan number.
        scan: u64,
        /// The values, by name.
        values: BTreeMap<String, Value>,
    },
    /// The simulator's state.
    State(State),
    /// The names that are missing.
    Missing(Vec<String>),
    /// The names that are forced.
    Forced(Vec<String>),
}

/// A reader of OIP's SSE stream over bounded lines.
pub struct Reader<R> {
    input: R,
    expected: ProgramIdentity,
    observations: Observations,
}

impl<R: BufRead> Reader<R> {
    /// Reads `reader` for `expected`'s module.
    #[must_use]
    pub fn new(reader: R, expected: ProgramIdentity) -> Self {
        Self {
            input: reader,
            expected,
            observations: Observations::default(),
        }
    }

    /// The observations since the latest hello.
    #[must_use]
    pub fn observations(&self) -> &Observations {
        &self.observations
    }

    /// Reads the next complete event. A hello clears the previous observations; a disconnect or
    /// any malformed, oversized or nonmatching event clears them too and fails.
    ///
    /// # Errors
    ///
    /// [`LiveLinkError::Protocol`] for a malformed or oversized event,
    /// [`LiveLinkError::Program`] for a hello or values of another module, OIP's error event, and
    /// a transport failure.
    pub fn next_event(&mut self) -> Result<Option<Event>, LiveLinkError> {
        self.next_event_bounded(MAX_DATA_BYTES)
    }

    pub(super) fn next_event_bounded(
        &mut self,
        limit: usize,
    ) -> Result<Option<Event>, LiveLinkError> {
        match self.read_event(limit) {
            Ok(Some((name, data))) => {
                let result = self.dispatch(&name, data);
                if result.is_err() {
                    self.clear();
                }
                result
            }
            Ok(None) => {
                self.clear();
                Ok(None)
            }
            Err(error) => {
                self.clear();
                Err(error)
            }
        }
    }

    fn dispatch(&mut self, name: &str, mut value: Value) -> Result<Option<Event>, LiveLinkError> {
        let event = match name {
            "hello" => {
                let hello = Hello::from_json(&value)?;
                if !hello.displays_values_for(&self.expected) {
                    return Err(LiveLinkError::Program);
                }
                self.observations = Observations {
                    hello: Some(hello.clone()),
                    forced: hello.forced.clone(),
                    state: Some(hello.state.clone()),
                    ..Observations::default()
                };
                Event::Hello(hello)
            }
            "values" => {
                let current = self.observations.hello.as_ref().ok_or_else(|| {
                    LiveLinkError::Protocol("OIP sent values before its hello".into())
                })?;
                if !current.displays_values_for(&self.expected) {
                    return Err(LiveLinkError::Program);
                }
                let time = number(&value, "time")?;
                let scan = value
                    .get("scan")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| LiveLinkError::Protocol("values has no scan".into()))?;
                let Some(Value::Object(entries)) = value.get_mut("values").map(Value::take) else {
                    return Err(LiveLinkError::Protocol(
                        "values has no values object".into(),
                    ));
                };
                let values: BTreeMap<_, _> = entries.into_iter().collect();
                self.observations.time = Some(time);
                self.observations.scan = Some(scan);
                self.observations.values.extend(values.clone());
                if self.observations.values.len() > super::MAX_STREAM_NAMES {
                    return Err(LiveLinkError::Protocol("too many stream names".into()));
                }
                Event::Values { time, scan, values }
            }
            "state" => {
                let state = State::from_json(&value)?;
                self.observations.state = Some(state.clone());
                Event::State(state)
            }
            "missing" => {
                let names = names(&value)?;
                for name in &names {
                    self.observations.values.remove(name);
                }
                self.observations.missing.clone_from(&names);
                Event::Missing(names)
            }
            "forced" => {
                let names = names(&value)?;
                self.observations.forced.clone_from(&names);
                Event::Forced(names)
            }
            "error" => return Err(LiveLinkError::Stream),
            _ => {
                return Err(LiveLinkError::Protocol("unknown OIP stream event".into()));
            }
        };
        Ok(Some(event))
    }

    fn read_event(&mut self, limit: usize) -> Result<Option<(String, Value)>, LiveLinkError> {
        let mut name = None;
        let mut data = None;
        loop {
            let mut line = Vec::new();
            // Read only the prefix until we know if this is the potentially large data line.
            (&mut self.input)
                .take(5)
                .read_until(b'\n', &mut line)
                .map_err(|error| transport(&error))?;
            if line.is_empty() {
                return if name.is_none() && data.is_none() {
                    Ok(None)
                } else {
                    Err(LiveLinkError::Protocol(
                        "OIP's stream ended inside an event".into(),
                    ))
                };
            }
            if line == b"data:" {
                if data.is_some() {
                    return Err(LiveLinkError::Protocol("OIP's data is not one line".into()));
                }
                data = Some(read_data(&mut self.input, limit)?);
                continue;
            }
            if !line.ends_with(b"\n") {
                (&mut self.input)
                    .take((MAX_FIELD_BYTES - line.len() + 1) as u64)
                    .read_until(b'\n', &mut line)
                    .map_err(|error| transport(&error))?;
            }
            if line.len() > MAX_FIELD_BYTES {
                return Err(LiveLinkError::Protocol("an SSE field is too long".into()));
            }
            let line = std::str::from_utf8(&line)
                .map_err(|_| LiveLinkError::Protocol("an SSE line is not UTF-8".into()))?;
            let line = line.strip_suffix('\n').ok_or_else(|| {
                LiveLinkError::Protocol("OIP's stream ended inside a field".into())
            })?;
            let line = line.strip_suffix('\r').unwrap_or(line);
            if line.is_empty() {
                if name.is_none() && data.is_none() {
                    continue;
                }
                let name = name.ok_or_else(|| {
                    LiveLinkError::Protocol("an SSE event has no event name".into())
                })?;
                let data =
                    data.ok_or_else(|| LiveLinkError::Protocol("an SSE event has no data".into()))?;
                return Ok(Some((name, data)));
            }
            if let Some(value) = line.strip_prefix("event:") {
                let value = value.strip_prefix(' ').unwrap_or(value);
                if name.replace(value.to_owned()).is_some() {
                    return Err(LiveLinkError::Protocol(
                        "an SSE event names itself twice".into(),
                    ));
                }
            }
        }
    }

    fn clear(&mut self) {
        self.observations = Observations::default();
    }
}

fn transport(error: &io::Error) -> LiveLinkError {
    LiveLinkError::Transport {
        message: error.to_string(),
    }
}

// Give serde_json EOF at the first newline. It can then validate the entire
// payload without retaining its escaped representation or eating the next event.
struct DataLine<'a, R> {
    input: &'a mut R,
    remaining: usize,
    ended: bool,
}

impl<R: BufRead> Read for DataLine<'_, R> {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if self.ended || output.is_empty() {
            return Ok(0);
        }
        let bytes = self.input.fill_buf()?;
        let chunk = &bytes[..bytes.len().min(output.len()).min(self.remaining + 1)];
        let end = chunk.iter().position(|&b| b == b'\n');
        let count = end.unwrap_or(chunk.len());
        if count > self.remaining {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "OIP data line too long",
            ));
        }
        output[..count].copy_from_slice(&chunk[..count]);
        self.ended = end.is_some();
        self.remaining -= count;
        self.input.consume(count + usize::from(self.ended));
        Ok(count)
    }
}

fn read_data<R: BufRead>(input: &mut R, limit: usize) -> Result<Value, LiveLinkError> {
    let line = DataLine {
        input,
        remaining: limit,
        ended: false,
    };
    serde_json::from_reader(BufReader::new(line)).map_err(|error| {
        if error.is_io() && error.io_error_kind() != Some(io::ErrorKind::InvalidData) {
            LiveLinkError::Transport {
                message: error.to_string(),
            }
        } else {
            LiveLinkError::Protocol("invalid or oversized OIP stream JSON".into())
        }
    })
}

fn number(value: &Value, field: &str) -> Result<f64, LiveLinkError> {
    value
        .get(field)
        .and_then(Value::as_f64)
        .ok_or_else(|| LiveLinkError::Protocol(format!("values has no number {field}")))
}

fn names(value: &Value) -> Result<Vec<String>, LiveLinkError> {
    let names = value
        .get("names")
        .and_then(Value::as_array)
        .ok_or_else(|| LiveLinkError::Protocol("a names event has no names".into()))?;
    names
        .iter()
        .map(|name| {
            name.as_str()
                .map(str::to_owned)
                .ok_or_else(|| LiveLinkError::Protocol("a name is not text".into()))
        })
        .collect()
}
