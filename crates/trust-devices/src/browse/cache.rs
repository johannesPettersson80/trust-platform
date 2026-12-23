//! What the devices answered (specification 25 §5.4): one slot per browse, filled by a background
//! thread, so that the pane opens at once and a later request reads the answer. An answer whose
//! number is older than the cached one never replaces it. The logins that the user gave for servers
//! that no project has yet stay here too, for as long as the panel is open.

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use serde_json::{Map, Value};

use super::run::{Below, Browsed, BrowsedNode, Resolved};
use crate::texts::browse as texts;

/// What came back from one device: nothing yet, its answer, or why there is none.
pub(crate) type Answer = Option<Result<Browsed, String>>;

/// What one browse read of a device.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Part {
    /// The device, or the variables of one of its ports.
    Port(u16),
    /// What is below one node of an OPC UA server.
    Group(String),
}

/// The browse answers of one session. A copy shares the answers, so an action's copy of the session
/// reads the same ones.
#[derive(Debug, Default, Clone)]
pub(crate) struct BrowseCache {
    slots: Arc<Mutex<HashMap<(String, Part), Slot>>>,
    /// What is still to be read of each device that is read now. A `TwinCAT` controller drops the
    /// first connection of a computer when it opens a second one, so its ports are read one after
    /// the other, in the order in which they were asked for.
    waiting: Arc<Mutex<HashMap<String, Turns>>>,
    logins: Arc<Mutex<HashMap<String, Login>>>,
}

/// The readings of one device that wait for their turn.
#[derive(Default)]
struct Turns(VecDeque<Box<dyn FnOnce() + Send>>);

impl fmt::Debug for Turns {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Turns({})", self.0.len())
    }
}

/// One browse: the number of the request that owns it, and its answer once the run finished.
#[derive(Debug, Default)]
struct Slot {
    /// How the device was reached. What the user then chooses is written for this device, whatever
    /// a later request names.
    target: Map<String, Value>,
    /// The number of the request that owns the slot.
    seq: Option<u64>,
    /// The answer, once the run finished.
    answer: Answer,
    /// Whether the run is still out.
    asking: bool,
}

/// How the user signs in to a server.
#[derive(Clone)]
pub(crate) struct Login {
    pub(crate) username: String,
    pub(crate) password: String,
}

// A debug print can reach a log.
impl fmt::Debug for Login {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Login(…)")
    }
}

impl BrowseCache {
    /// Reads the device of `resolved` with `run` in the background, unless that was done for a
    /// request as new as `seq`.
    pub(crate) fn open<F>(&self, resolved: &Resolved, seq: u64, run: F)
    where
        F: FnOnce() -> Result<Browsed, String> + Send + 'static,
    {
        self.start(resolved, Part::Port(resolved.port), seq, run);
    }

    /// As [`Self::open`] for what is below `node`.
    pub(crate) fn open_group<F>(&self, resolved: &Resolved, node: &str, seq: u64, run: F)
    where
        F: FnOnce() -> Result<Browsed, String> + Send + 'static,
    {
        self.start(resolved, Part::Group(node.to_owned()), seq, run);
    }

    fn start<F>(&self, resolved: &Resolved, part: Part, seq: u64, run: F)
    where
        F: FnOnce() -> Result<Browsed, String> + Send + 'static,
    {
        let key = (resolved.device.clone(), part);
        {
            let mut table = lock(&self.slots);
            let current = table.get(&key).and_then(|slot| slot.seq);
            if current.is_some_and(|current| current >= seq) {
                return;
            }
            table.insert(
                key.clone(),
                Slot {
                    target: resolved.params.clone(),
                    seq: Some(seq),
                    answer: None,
                    asking: true,
                },
            );
        }
        let slots = Arc::clone(&self.slots);
        let device = key.0.clone();
        let owned = key.clone();
        let read = move || {
            // A defect in the reading of one device must not leave the pane reading for ever.
            let answer = catch_unwind(AssertUnwindSafe(run))
                .unwrap_or_else(|_| Err(texts::NOT_READ.to_owned()));
            let mut table = lock(&slots);
            if let Some(slot) = table.get_mut(&owned).filter(|slot| slot.seq == Some(seq)) {
                slot.answer = Some(answer);
                slot.asking = false;
            }
        };
        let mut waiting = lock(&self.waiting);
        if let Some(turns) = waiting.get_mut(&device) {
            turns.0.push_back(Box::new(read));
            return;
        }
        waiting.insert(device.clone(), Turns::default());
        drop(waiting);
        let waiting = Arc::clone(&self.waiting);
        let started = thread::Builder::new()
            .name("devices-browse".to_owned())
            .spawn(move || {
                read();
                read_in_turn(&waiting, &device);
            });
        if let Err(error) = started {
            lock(&self.waiting).remove(&key.0);
            if let Some(slot) = lock(&self.slots).get_mut(&key) {
                slot.answer = Some(Err(error.to_string()));
                slot.asking = false;
            }
        }
    }

    /// The ports of the device of `resolved` that were read, or are being read.
    pub(crate) fn ports(&self, resolved: &Resolved) -> Vec<u16> {
        lock(&self.slots)
            .keys()
            .filter(|(device, _)| *device == resolved.device)
            .filter_map(|(_, part)| match part {
                Part::Port(port) => Some(*port),
                Part::Group(_) => None,
            })
            .collect()
    }

    /// How the device of `resolved` was reached.
    pub(crate) fn target(&self, resolved: &Resolved) -> Option<Map<String, Value>> {
        let key = (resolved.device.clone(), Part::Port(resolved.port));
        lock(&self.slots).get(&key).map(|slot| slot.target.clone())
    }

    /// The answers of every port of the device that `resolved` names, by port. A device without
    /// ports has one answer, with the groups that the user opened in it.
    pub(crate) fn answers(&self, resolved: &Resolved) -> Vec<(u16, Answer)> {
        let slots = lock(&self.slots);
        let mut answers = Vec::new();
        let mut groups = HashMap::new();
        for ((device, part), slot) in slots.iter() {
            if *device != resolved.device {
                continue;
            }
            match part {
                Part::Port(port) => answers.push((*port, slot.answer.clone())),
                Part::Group(node) => {
                    groups.insert(node.as_str(), &slot.answer);
                }
            }
        }
        answers.sort_by_key(|(port, _)| *port);
        if !groups.is_empty() {
            for (_, answer) in &mut answers {
                if let Some(Ok(browsed)) = answer {
                    fill(&mut browsed.tree, &groups);
                }
            }
        }
        answers
    }

    /// Keeps the login that the user gave for the server at `endpoint`.
    pub(crate) fn sign_in(&self, endpoint: &str, login: Login) {
        lock(&self.logins).insert(endpoint.to_owned(), login);
    }

    /// The login that the user gave for the server at `endpoint`.
    pub(crate) fn login(&self, endpoint: &str) -> Option<Login> {
        lock(&self.logins).get(endpoint).cloned()
    }

    /// Whether any browse run is still out, so a test can wait for the next poll's answer.
    #[cfg(test)]
    pub(crate) fn asking(&self) -> bool {
        lock(&self.slots).values().any(|slot| slot.asking)
    }
}

/// Reads what waits for `device`, one after the other, until nothing does.
fn read_in_turn(waiting: &Mutex<HashMap<String, Turns>>, device: &str) {
    loop {
        let next = {
            let mut waiting = lock(waiting);
            let next = waiting
                .get_mut(device)
                .and_then(|turns| turns.0.pop_front());
            if next.is_none() {
                waiting.remove(device);
            }
            next
        };
        let Some(read) = next else {
            return;
        };
        read();
    }
}

/// Puts what was read below the opened `groups` into `nodes`.
fn fill(nodes: &mut [BrowsedNode], groups: &HashMap<&str, &Answer>) {
    for node in nodes {
        let opened = node.node_id.as_deref().and_then(|id| groups.get(id));
        if node.below == Below::Unread
            && let Some(answer) = opened
        {
            node.below = match answer {
                None => Below::Reading,
                Some(Err(reason)) => Below::Refused(reason.clone()),
                Some(Ok(browsed)) => {
                    if let Some(error) = &browsed.error {
                        Below::Refused(error.message.clone())
                    } else {
                        node.children = browsed.tree.clone();
                        for child in &mut node.children {
                            child.move_below(&node.path);
                        }
                        Below::Read
                    }
                }
            };
        }
        fill(&mut node.children, groups);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
