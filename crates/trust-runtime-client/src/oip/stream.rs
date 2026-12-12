//! The SSE reader of OIP's `/v1/stream` (specification 25 §6.11): the hello event, values, state,
//! missing and forced names. Observations exist only while the stream's hello names the expected
//! module; a new hello, a disconnect and any malformed event clear them, so no stale value stays.

use std::collections::BTreeMap;
use std::io::BufRead;

use serde_json::Value;

use super::transport::MAX_STREAM_LINE;
use super::{Hello, LiveLinkError, ProgramIdentity, State};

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
        match self.read_event() {
            Ok(Some((name, data))) => {
                let result = self.dispatch(&name, &data);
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

    fn dispatch(&mut self, name: &str, data: &str) -> Result<Option<Event>, LiveLinkError> {
        let value: Value = serde_json::from_str(data)
            .map_err(|_| LiveLinkError::Protocol("invalid stream JSON".into()))?;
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
                let values = values(&value)?;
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

    fn read_event(&mut self) -> Result<Option<(String, String)>, LiveLinkError> {
        let mut name = None;
        let mut data = None;
        loop {
            let Some(line) = read_line(&mut self.input)? else {
                return if name.is_none() && data.is_none() {
                    Ok(None)
                } else {
                    Err(LiveLinkError::Protocol(
                        "OIP's stream ended inside an event".into(),
                    ))
                };
            };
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
            if line.starts_with(':') {
                continue;
            }
            let (field, value) = line.split_once(':').unwrap_or((line.as_str(), ""));
            let value = value.strip_prefix(' ').unwrap_or(value);
            match field {
                "event" if name.replace(value.to_owned()).is_some() => {
                    return Err(LiveLinkError::Protocol(
                        "an SSE event names itself twice".into(),
                    ));
                }
                "data" if data.replace(value.to_owned()).is_some() => {
                    return Err(LiveLinkError::Protocol("OIP's data is not one line".into()));
                }
                _ => {}
            }
        }
    }

    fn clear(&mut self) {
        self.observations = Observations::default();
    }
}

fn read_line<R: BufRead>(reader: &mut R) -> Result<Option<String>, LiveLinkError> {
    let mut bytes = Vec::new();
    loop {
        let available = reader
            .fill_buf()
            .map_err(|error| LiveLinkError::Transport {
                message: error.to_string(),
            })?;
        if available.is_empty() {
            if bytes.is_empty() {
                return Ok(None);
            }
            break;
        }
        let end = available.iter().position(|&byte| byte == b'\n');
        let take = end.unwrap_or(available.len());
        if bytes.len() + take > MAX_STREAM_LINE {
            return Err(LiveLinkError::Protocol(format!(
                "an SSE line is longer than {MAX_STREAM_LINE} bytes"
            )));
        }
        bytes.extend_from_slice(&available[..take]);
        reader.consume(take + usize::from(end.is_some()));
        if end.is_some() {
            break;
        }
    }
    if bytes.last() == Some(&b'\n') {
        bytes.pop();
        if bytes.last() == Some(&b'\r') {
            bytes.pop();
        }
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| LiveLinkError::Protocol("an SSE line is not UTF-8".into()))
}

fn number(value: &Value, field: &str) -> Result<f64, LiveLinkError> {
    value
        .get(field)
        .and_then(Value::as_f64)
        .ok_or_else(|| LiveLinkError::Protocol(format!("values has no number {field}")))
}

fn values(value: &Value) -> Result<BTreeMap<String, Value>, LiveLinkError> {
    let object = value
        .get("values")
        .and_then(Value::as_object)
        .ok_or_else(|| LiveLinkError::Protocol("values has no values object".into()))?;
    Ok(object
        .iter()
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect())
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
