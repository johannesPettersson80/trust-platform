//! Reuse the declarations of a project's sources (specification 44 §6.7) between reads of
//! unchanged source text under the same vendor profile. A mutable borrow irrevocably excludes
//! those declarations from reuse.
use super::LoadedSource;
use std::collections::VecDeque;
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use trust_runtime::harness::Declarations;
use trust_runtime::stdlib::conversions::ConversionProfile;

const CAPACITY: usize = 2;
const MAX_SOURCE_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, PartialEq, Eq)]
struct Key {
    root: PathBuf,
    profile: ConversionProfile,
    sources: Vec<(PathBuf, String)>,
}
struct Entry {
    key: Key,
    runtime: Declarations,
}
#[derive(Default)]
struct CacheState {
    entries: VecDeque<Entry>,
    active: Vec<Key>,
}
#[derive(Default)]
struct Cache {
    state: Mutex<CacheState>,
    available: Condvar,
}
struct Lease {
    cache: Arc<Cache>,
    key: Key,
}
impl Drop for Lease {
    fn drop(&mut self) {
        let mut state = self
            .cache
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        state.active.retain(|key| key != &self.key);
        self.cache.available.notify_all();
    }
}

/// A project's declarations, from the cache or built afresh.
pub(super) struct CachedRuntime {
    runtime: Option<Declarations>,
    owner: Option<Lease>,
}
impl From<Declarations> for CachedRuntime {
    fn from(runtime: Declarations) -> Self {
        Self {
            runtime: Some(runtime),
            owner: None,
        }
    }
}
impl Deref for CachedRuntime {
    type Target = Declarations;
    fn deref(&self) -> &Declarations {
        self.runtime.as_ref().expect("owned compilation")
    }
}
impl DerefMut for CachedRuntime {
    fn deref_mut(&mut self) -> &mut Declarations {
        if self.owner.is_some() {
            trust_hir::timing::event("cache.discard_on_mutable_access", 1);
        }
        self.owner = None;
        self.runtime.as_mut().expect("owned compilation")
    }
}
impl Drop for CachedRuntime {
    fn drop(&mut self) {
        let Some(owner) = self.owner.take() else {
            return;
        };
        if let Some(runtime) = self.runtime.take() {
            let mut state = owner
                .cache
                .state
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            state.entries.retain(|entry| entry.key != owner.key);
            state.entries.push_front(Entry {
                key: owner.key.clone(),
                runtime,
            });
            state.entries.truncate(CAPACITY);
        }
        // Releasing the lease wakes exact-source waiters only after restoring the pristine entry.
    }
}
impl Cache {
    fn compile(
        self: &Arc<Self>,
        root: &Path,
        profile: ConversionProfile,
        sources: &[LoadedSource],
        build: impl FnOnce() -> Result<Declarations, String>,
    ) -> Result<CachedRuntime, String> {
        if sources
            .iter()
            .map(|source| source.text.len())
            .sum::<usize>()
            > MAX_SOURCE_BYTES
        {
            return build().map(Into::into);
        }
        let key = Key {
            root: root.to_owned(),
            profile,
            sources: sources
                .iter()
                .map(|source| (source.path.clone(), source.text.clone()))
                .collect(),
        };
        let found = {
            let _wait = trust_hir::timing::CompilerStage::new("hmi.cache.acquire", sources.len());
            let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
            while state.active.contains(&key) {
                trust_hir::timing::event("cache.wait", 1);
                state = self
                    .available
                    .wait(state)
                    .unwrap_or_else(|error| error.into_inner());
            }
            state.active.push(key.clone());
            state
                .entries
                .iter()
                .position(|entry| entry.key == key)
                .and_then(|index| state.entries.remove(index))
        };
        // Errors and unwinding release the lease too. Different source snapshots never share state.
        let owner = Lease {
            cache: self.clone(),
            key,
        };

        let runtime = match found {
            Some(entry) => {
                trust_hir::timing::event("cache.hit", 1);
                entry.runtime
            }
            None => {
                trust_hir::timing::event("cache.miss", 1);
                build()?
            }
        };
        Ok(CachedRuntime {
            runtime: Some(runtime),
            owner: Some(owner),
        })
    }
}

pub(super) fn compile(
    root: &Path,
    profile: ConversionProfile,
    sources: &[LoadedSource],
    build: impl FnOnce() -> Result<Declarations, String>,
) -> Result<CachedRuntime, String> {
    static CACHE: OnceLock<Arc<Cache>> = OnceLock::new();
    CACHE
        .get_or_init(|| Arc::new(Cache::default()))
        .compile(root, profile, sources, build)
}

/// Bindings include a bounded alarm-message inspection. Retain its immutable response
/// separately so it never consumes or contaminates a pristine entry.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct BindingsKey {
    source: Key,
    sources_root: PathBuf,
}
type BindingResponses = VecDeque<(BindingsKey, serde_json::Value)>;
fn binding_responses() -> &'static Mutex<BindingResponses> {
    static RESPONSES: OnceLock<Mutex<BindingResponses>> = OnceLock::new();
    RESPONSES.get_or_init(|| Mutex::new(VecDeque::new()))
}
pub(super) fn bindings_key(
    root: &Path,
    sources_root: &Path,
    profile: ConversionProfile,
    sources: &[LoadedSource],
) -> Option<BindingsKey> {
    (sources
        .iter()
        .map(|source| source.text.len())
        .sum::<usize>()
        <= MAX_SOURCE_BYTES)
        .then(|| BindingsKey {
            source: Key {
                root: root.to_owned(),
                profile,
                sources: sources
                    .iter()
                    .map(|source| (source.path.clone(), source.text.clone()))
                    .collect(),
            },
            sources_root: sources_root.to_owned(),
        })
}
pub(super) fn read_bindings(key: &BindingsKey) -> Option<serde_json::Value> {
    let mut responses = binding_responses()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let index = responses.iter().position(|(stored, _)| stored == key)?;
    let entry = responses.remove(index)?;
    let value = entry.1.clone();
    responses.push_front(entry);
    Some(value)
}
pub(super) fn store_bindings(key: BindingsKey, value: serde_json::Value) {
    if value.get("ok").and_then(serde_json::Value::as_bool) != Some(true)
        || value.to_string().len() > 8 * 1024 * 1024
    {
        return;
    }
    let mut responses = binding_responses()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    responses.retain(|(stored, _)| stored != &key);
    responses.push_front((key, value));
    responses.truncate(CAPACITY);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use trust_runtime::harness::CompileSession;
    use trust_runtime::hmi::member_paths::{resolve_member, MemberPath};
    use trust_runtime::value::Value;

    /// The declarations of one source text.
    fn declarations(text: &str) -> Result<Declarations, String> {
        CompileSession::from_source(text)
            .declarations()
            .map_err(|error| error.to_string())
    }

    #[test]
    fn unchanged_reads_reuse_compilation_but_edits_and_other_projects_do_not() {
        let cache = Arc::new(Cache::default());
        let builds = Cell::new(0);
        let source = |value: &str| {
            vec![LoadedSource {
                path: "src/main.st".into(),
                text: format!("PROGRAM Main VAR Number : INT := {value}; END_VAR END_PROGRAM"),
            }]
        };
        let one = source("1");
        let two = source("2");
        let compile = |root: &str, sources: &[LoadedSource]| {
            cache.compile(Path::new(root), ConversionProfile::Iec, sources, || {
                builds.set(builds.get() + 1);
                declarations(&sources[0].text)
            })
        };
        drop(compile("first", &one).unwrap());
        drop(compile("first", &one).unwrap());
        assert_eq!(builds.get(), 1);
        let changed = compile("first", &two).unwrap();
        assert_eq!(
            resolve_member(
                &MemberPath::parse("Main.Number").unwrap(),
                changed.metadata(),
                changed.storage()
            ),
            Some(&Value::Int(2))
        );
        drop(changed);
        drop(compile("second", &two).unwrap());
        assert_eq!(builds.get(), 3);
        let invalid = source("missing_name");
        assert!(
            compile("first", &invalid).is_err(),
            "an invalid edited buffer must not reuse old declarations"
        );
        assert_eq!(builds.get(), 4);
        drop(compile("first", &one).unwrap());
        assert_eq!(
            builds.get(),
            5,
            "the oldest of three source versions was evicted"
        );
    }

    /// The same sources under another vendor profile build again (specification 14 §6.6.2): the
    /// method without an access specifier is PUBLIC under the CODESYS rules and PROTECTED under
    /// the IEC rules. Catches a compilation reused after the project's `vendor_profile` changed.
    #[test]
    fn a_compilation_is_not_reused_under_another_vendor_profile() {
        let cache = Arc::new(Cache::default());
        let builds = Cell::new(0);
        let sources = vec![LoadedSource {
            path: "src/main.st".into(),
            text: "FUNCTION_BLOCK FB_PI\nVAR\n    integral : REAL;\nEND_VAR\nMETHOD Reset\nintegral := 0.0;\nEND_METHOD\nEND_FUNCTION_BLOCK\nPROGRAM Main\nVAR\n    pi : FB_PI;\nEND_VAR\npi.Reset();\nEND_PROGRAM\n".into(),
        }];
        let compile = |profile: ConversionProfile| {
            cache.compile(Path::new("profiles"), profile, &sources, || {
                builds.set(builds.get() + 1);
                CompileSession::from_source(&sources[0].text)
                    .with_conversion_profile(profile)
                    .declarations()
                    .map_err(|error| error.to_string())
            })
        };
        drop(compile(ConversionProfile::Codesys).expect("PUBLIC under the CODESYS rules"));
        assert!(
            compile(ConversionProfile::Iec).is_err(),
            "PROTECTED under the IEC rules"
        );
        assert_eq!(builds.get(), 2);
    }

    #[test]
    fn concurrent_unchanged_reads_compile_once() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let cache = Arc::new(Cache::default());
        let builds = AtomicUsize::new(0);
        let start = std::sync::Barrier::new(4);
        let sources = vec![LoadedSource {
            path: "src/main.st".into(),
            text: "PROGRAM Main VAR Number : INT := 3; END_VAR END_PROGRAM".into(),
        }];
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    start.wait();
                    let runtime = cache
                        .compile(
                            Path::new("concurrent"),
                            ConversionProfile::Iec,
                            &sources,
                            || {
                                builds.fetch_add(1, Ordering::SeqCst);
                                declarations(&sources[0].text)
                            },
                        )
                        .unwrap();
                    assert_eq!(
                        resolve_member(
                            &MemberPath::parse("Main.Number").unwrap(),
                            runtime.metadata(),
                            runtime.storage()
                        ),
                        Some(&Value::Int(3))
                    );
                });
            }
        });
        assert_eq!(builds.load(Ordering::SeqCst), 1);
    }

    /// Declarations borrowed mutably are not handed out again: the next read builds afresh and
    /// reads the declared starting value. Catches an entry a caller could change for the others.
    #[test]
    fn mutably_borrowed_declarations_cannot_contaminate_later_metadata_reads() {
        let cache = Arc::new(Cache::default());
        let sources = vec![LoadedSource {
            path: "src/main.st".into(),
            text: "PROGRAM Main VAR Number : INT; END_VAR Number := 7; END_PROGRAM".into(),
        }];
        let builds = Cell::new(0);
        let compile = || {
            cache.compile(
                Path::new("execution"),
                ConversionProfile::Iec,
                &sources,
                || {
                    builds.set(builds.get() + 1);
                    declarations(&sources[0].text)
                },
            )
        };
        let mut first = compile().unwrap();
        let borrowed: &mut Declarations = &mut first;
        assert!(borrowed.metadata().programs().values().next().is_some());
        drop(first);
        let second = compile().unwrap();
        assert_eq!(builds.get(), 2);
        assert_eq!(
            resolve_member(
                &MemberPath::parse("Main.Number").unwrap(),
                second.metadata(),
                second.storage()
            ),
            Some(&Value::Int(0))
        );
    }
}
