/// The thread that takes each runtime event from the debug control, for the log and the event
/// store, and the launcher's wait for it at the exit (specification 11, the runtime's structured
/// logging): the events that the resource records until its thread ends, the stop's
/// `runtime_safe_state_applied` among them, are logged before `runtime_exit`.
struct EventLog {
    /// Sent once the thread has taken every event and the channel's sender is gone.
    done: std::sync::mpsc::Receiver<()>,
}

/// How long the exit waits for the event log. It takes the stop's few events at once; the bound
/// keeps an output that blocks from holding the process.
const EVENT_LOG_DRAIN_LIMIT: std::time::Duration = std::time::Duration::from_secs(2);

impl EventLog {
    /// Streams the runtime events of `debug` to `take`, in order, on a thread of its own.
    fn start(
        debug: &trust_runtime::debug::DebugControl,
        mut take: impl FnMut(trust_runtime::debug::RuntimeEvent) + Send + 'static,
    ) -> Self {
        let (event_tx, event_rx) = std::sync::mpsc::channel();
        debug.set_runtime_sender(event_tx);
        let (done_tx, done) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for event in event_rx {
                take(event);
            }
            let _ = done_tx.send(());
        });
        Self { done }
    }

    /// Ends the stream once the resource's thread has ended: the sender goes, and the thread takes
    /// the events sent before it. Waits for that at most `limit`, and says whether it ended.
    fn finish(self, debug: &trust_runtime::debug::DebugControl, limit: std::time::Duration) -> bool {
        debug.clear_runtime_sender();
        self.done.recv_timeout(limit).is_ok()
    }
}
