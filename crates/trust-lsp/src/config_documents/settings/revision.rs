//! What the user's unsaved changes were made on (specification 25 §5.9). A change names a setting by its
//! place in the file, so that it could reach another connection that has this place by now, or the file of
//! another folder. The page keeps the revision of what it showed when the first change was made, and
//! only changes that still mean the same are made on a newer text.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::Change;

/// The documents of an answer, by their names.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Revision(BTreeMap<String, Seen>);

/// One document as an answer showed it. Every text in it is a digest.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Seen {
    /// Whose text it is: the file, or the chip.
    of: String,
    /// The whole text.
    text: String,
    /// The entries of each list that lies in no other list, by the path of the list.
    lists: BTreeMap<String, Vec<String>>,
}

/// Why changes do not reach what they were made for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Moved {
    /// The document is another file, or another chip.
    Document,
    /// The entry that a change names is another one by now.
    Entry,
}

impl Revision {
    /// The revision that a request names; empty for one that nobody gave.
    pub(super) fn named(text: Option<&str>) -> Self {
        text.and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or_default()
    }

    /// As an answer gives it.
    pub(super) fn text(&self) -> String {
        json!(self).to_string()
    }

    /// Adds the document `name`: the one that `of` tells from every other of that name, with its
    /// `text` and the `values` in it.
    pub(super) fn add(&mut self, name: &str, of: &[u8], text: &[u8], values: &Value) {
        let mut lists = BTreeMap::new();
        collect(values, &mut Vec::new(), &mut lists);
        let seen = Seen {
            of: digest(of),
            text: digest(text),
            lists,
        };
        self.0.insert(name.to_owned(), seen);
    }

    /// This revision, with what `earlier` knew of the documents that cannot be read now.
    pub(super) fn keeping(mut self, earlier: Self) -> Self {
        for (name, seen) in earlier.0 {
            self.0.entry(name).or_insert(seen);
        }
        self
    }

    /// The documents in which `changes`, made on this revision, mean something else than in `now`. A file
    /// that cannot be read now is none of them: nothing is written into it.
    pub(super) fn moved(&self, now: &Self, changes: &[Change]) -> BTreeMap<String, Moved> {
        let names: BTreeSet<&String> = changes.iter().map(|change| &change.document).collect();
        names
            .into_iter()
            .filter_map(|name| {
                let now = now.0.get(name)?;
                let why = match self.0.get(name).filter(|seen| seen.of == now.of) {
                    None => Moved::Document,
                    Some(seen) => {
                        let own: Vec<&Change> = changes
                            .iter()
                            .filter(|change| change.document == *name)
                            .collect();
                        if seen.text == now.text || seen.fits(now, &own) {
                            return None;
                        }
                        Moved::Entry
                    }
                };
                Some((name.clone(), why))
            })
            .collect()
    }
}

/// Where a change is made.
struct Place {
    /// The outermost list that holds it, by its path.
    list: Option<String>,
    /// The entry of that list.
    entry: Option<usize>,
    /// Whether the change counts the entries, as adding and removing one does.
    counts: bool,
}

impl Seen {
    /// Whether each of the changes `own` names the same entry in `now`. Where one counts the entries of a
    /// list, the whole list has to be the same.
    fn fits(&self, now: &Self, own: &[&Change]) -> bool {
        let places: Option<Vec<Place>> = own.iter().map(|change| self.place(now, change)).collect();
        let Some(places) = places else {
            return false;
        };
        places.iter().all(|place| {
            let Some(list) = &place.list else {
                return true;
            };
            let (then, now) = (self.lists.get(list), now.lists.get(list));
            let counted = places
                .iter()
                .any(|other| other.counts && other.list == place.list);
            match place.entry.filter(|_| !counted) {
                Some(entry) => {
                    let own = then.and_then(|list| list.get(entry));
                    own.is_some() && own == now.and_then(|list| list.get(entry))
                }
                None => then == now,
            }
        })
    }

    /// Where `change` is; `None` when nothing can tell.
    fn place(&self, now: &Self, change: &Change) -> Option<Place> {
        let path: Vec<String> = serde_json::from_str(&change.id).ok()?;
        let (list, length) = (1..=path.len())
            .map(|length| (json!(path[..length]).to_string(), length))
            .find(|(list, _)| self.lists.contains_key(list) || now.lists.contains_key(list))
            .unzip();
        let rest = &path[length.unwrap_or(path.len())..];
        Some(Place {
            list,
            entry: rest.first().and_then(|entry| entry.parse().ok()),
            counts: change.op != "set" && rest.len() <= 1,
        })
    }
}

/// Puts the entries of every outermost list in `value`, which is at `path`, into `lists`.
fn collect(value: &Value, path: &mut Vec<String>, lists: &mut BTreeMap<String, Vec<String>>) {
    match value {
        Value::Object(fields) => {
            for (key, value) in fields {
                path.push(key.clone());
                collect(value, path, lists);
                path.pop();
            }
        }
        Value::Array(entries) => {
            let entries = entries
                .iter()
                .map(|entry| digest(entry.to_string().as_bytes()));
            lists.insert(json!(path).to_string(), entries.collect());
        }
        _ => {}
    }
}

fn digest(bytes: &[u8]) -> String {
    hex::encode(&Sha256::digest(bytes)[..8])
}

#[cfg(test)]
#[path = "revision_tests.rs"]
mod tests;
