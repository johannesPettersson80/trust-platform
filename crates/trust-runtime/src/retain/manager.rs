use trust_runtime_core::retain::capture::RetainCapture;

/// Retain storage backend.
pub trait RetainStore: Send {
    fn load(&self) -> Result<RetainSnapshot, RuntimeError>;
    fn store(&self, snapshot: &RetainSnapshot) -> Result<(), RuntimeError>;

    /// Stores the STRN v3 `payload` a capture staged, as [`RetainStore::store`] stores the snapshot
    /// it holds: a compiled program's capture writes the payload itself (specification 44 §11).
    ///
    /// # Errors
    ///
    /// [`RuntimeError::RetainStore`] when the payload does not decode or cannot be stored.
    fn store_payload(&self, payload: &[u8]) -> Result<(), RuntimeError> {
        let snapshot = trust_runtime_core::retain::codec::decode_snapshot_payload_v3(payload)?;
        self.store(&RetainSnapshot::from_values(snapshot.into_values()))
    }
}

/// The hosted persistence adapter: a store plus the capture rule shared with the chips
/// (`trust-runtime-core::retain::capture`, specification 11 §6.7, specification 34 §10). A due
/// save is written by the retain writer, a thread of its own, so that no scan waits for the
/// storage.
pub struct RetainManager {
    store: Option<writer::SharedStore>,
    capture: RetainCapture,
    /// The writer of the due saves, started at the first one.
    writer: Option<writer::RetainWriter>,
    /// A failed write, which the next scan's capture fails with.
    failed: Option<RuntimeError>,
}

impl Default for RetainManager {
    fn default() -> Self {
        Self {
            store: None,
            capture: RetainCapture::new(),
            writer: None,
            failed: None,
        }
    }
}

impl std::fmt::Debug for RetainManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RetainManager")
            .field("store_configured", &self.store.is_some())
            .field("save_interval", &self.capture.interval())
            .field("last_save", &self.capture.last_save())
            .field("dirty", &self.capture.is_dirty())
            .field("has_snapshot", &self.capture.has_image())
            .field(
                "writing",
                &self.writer.as_ref().is_some_and(writer::RetainWriter::busy),
            )
            .finish()
    }
}

impl RetainManager {
    pub fn configure(
        &mut self,
        store: Option<Box<dyn RetainStore>>,
        save_interval: Option<Duration>,
        now: Duration,
    ) {
        // The write in flight of the store being replaced ends first.
        self.writer = None;
        self.failed = None;
        self.store = store.map(|store| std::sync::Arc::new(std::sync::Mutex::new(store)));
        self.capture.configure(save_interval, now);
    }

    pub fn set_save_interval(&mut self, interval: Option<Duration>) {
        self.capture.set_interval(interval);
    }

    /// The configured checkpoint interval, read back for inspection.
    #[must_use]
    pub fn save_interval(&self) -> Option<Duration> {
        self.capture.interval()
    }

    pub fn mark_dirty(&mut self) {
        self.capture.mark_dirty();
    }

    pub fn has_store(&self) -> bool {
        self.store.is_some()
    }

    pub fn load(&self) -> Result<RetainSnapshot, RuntimeError> {
        let Some(store) = self.store.as_ref() else {
            return Ok(RetainSnapshot::default());
        };
        writer::with_store(store, |store| store.load())
    }

    /// Whether the shared capture rule wants a checkpoint now (specification 11 §6.7).
    pub fn should_save(&self, now: Duration) -> bool {
        self.capture.should_save(now)
    }

    /// Stage `snapshot` in the shared capture and let its unchanged-image skip decide whether the
    /// store is written (specification 11 §6.7). A failed write leaves the snapshot dirty, so a
    /// later save may retry.
    pub fn save_snapshot(
        &mut self,
        snapshot: RetainSnapshot,
        now: Duration,
    ) -> Result<(), RuntimeError> {
        let Some(store) = self.store.clone() else {
            return Ok(());
        };
        // The staged image is the one in flight until its write ends.
        self.settle(true);
        if !stage_image(&mut self.capture, snapshot.values())? {
            self.capture.unchanged(now);
            return Ok(());
        }
        writer::with_store(&store, |store| store.store(&snapshot))?;
        self.capture.accept(now);
        Ok(())
    }

    /// Takes the end of the write in flight, waiting for it when `wait`: a written image is the
    /// written payload as of its scan, and a failed write is kept for the next scan's capture
    /// (specification 11 §6.7).
    fn settle(&mut self, wait: bool) {
        let Some((captured_at, result)) =
            self.writer.as_mut().and_then(|writer| writer.ended(wait))
        else {
            return;
        };
        match result {
            Ok(()) => self.capture.accept(captured_at),
            Err(error) => self.failed = Some(error),
        }
    }
}

/// Stage the engine's captured image in the shared capture and report whether it changed
/// (specification 11 §6.7).
///
/// The hosted adapter captures the image through the engine's own snapshot, so this is where the
/// host's named values meet the portable capture.
fn stage_image(
    capture: &mut RetainCapture,
    values: &indexmap::IndexMap<smol_str::SmolStr, Value>,
) -> Result<bool, RuntimeError> {
    capture.stage_values(values)?;
    Ok(capture.image_changed())
}

/// A compiled program's retained values go to the same store, with the same capture rule, as the
/// bytecode engine's (specification 44 §11, §8.8): a scan marks them dirty and a due capture writes
/// them when they changed; a stop writes them when they changed; a warm restart loads them.
impl trust_runtime_services::runner::CycleRetain for RetainManager {
    fn persists(&self) -> bool {
        self.store.is_some()
    }

    fn reserve(&mut self, bytes: usize) -> Result<(), RuntimeError> {
        if self.store.is_none() {
            return Ok(());
        }
        self.capture.reserve(bytes)
    }

    fn capture_with(
        &mut self,
        now: Duration,
        fill: &mut dyn FnMut(&mut RetainCapture) -> Result<(), RuntimeError>,
    ) -> Result<(), RuntimeError> {
        if self.store.is_none() {
            return Ok(());
        }
        // The end of a write is taken before this scan's dirty mark, which its acceptance clears.
        self.settle(false);
        self.capture.mark_dirty();
        if let Some(error) = self.failed.take() {
            return Err(error);
        }
        let writing = self.writer.as_ref().is_some_and(writer::RetainWriter::busy);
        if writing || !self.capture.should_save(now) {
            return Ok(());
        }
        self.begin_write(now, fill)
    }

    /// A computer's retain writer writes the file on a thread of its own, so no save waits for a
    /// step; a scan's capture takes the end of a write.
    fn step(&mut self) {}

    fn set_save_interval(&mut self, interval: Option<Duration>) {
        RetainManager::set_save_interval(self, interval);
    }

    fn save_with(
        &mut self,
        now: Duration,
        fill: &mut dyn FnMut(&mut RetainCapture) -> Result<(), RuntimeError>,
    ) -> Result<(), RuntimeError> {
        if self.store.is_none() {
            return Ok(());
        }
        // The stop's save of the newest values supersedes a failure of the write in flight.
        self.settle(true);
        self.failed = None;
        self.write_captured(now, fill)
    }

    /// Loads the retain file once the write in flight ends; a failure of that write stays for the
    /// first scan after the restart (specification 11 §6.7).
    fn recover(&mut self) -> Result<trust_runtime_core::retain::RetainSnapshot, RuntimeError> {
        self.settle(true);
        self.load().map(|snapshot| snapshot.inner)
    }
}

impl RetainManager {
    /// Captures the values with `fill` and writes them, before it returns, when they differ from
    /// the values written last: a stop's save (specification 11 §6.7). A failed write leaves the
    /// capture dirty, so a later save retries.
    fn write_captured(
        &mut self,
        now: Duration,
        fill: &mut dyn FnMut(&mut RetainCapture) -> Result<(), RuntimeError>,
    ) -> Result<(), RuntimeError> {
        let Some(store) = self.store.clone() else {
            return Ok(());
        };
        fill(&mut self.capture)?;
        if !self.capture.image_changed() {
            self.capture.unchanged(now);
            return Ok(());
        }
        writer::with_store(&store, |store| {
            store.store_payload(self.capture.staged_payload())
        })?;
        self.capture.accept(now);
        Ok(())
    }

    /// Captures the values with `fill` and, when they differ from the values written last, gives
    /// them to the retain writer, which writes them while the next scans run (specification 11
    /// §6.7). The capture stays as staged until the write ends.
    fn begin_write(
        &mut self,
        now: Duration,
        fill: &mut dyn FnMut(&mut RetainCapture) -> Result<(), RuntimeError>,
    ) -> Result<(), RuntimeError> {
        let Some(store) = self.store.clone() else {
            return Ok(());
        };
        fill(&mut self.capture)?;
        if !self.capture.image_changed() {
            self.capture.unchanged(now);
            return Ok(());
        }
        let writer = match self.writer.as_mut() {
            Some(writer) => writer,
            None => self.writer.insert(writer::RetainWriter::start(store)?),
        };
        writer.begin(self.capture.staged_payload(), now)
    }
}
