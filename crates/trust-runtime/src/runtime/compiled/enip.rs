//! The EtherNet/IP driver of a compiled program on a computer (specification 50): its cyclic
//! connections bind the program's globals by name and cross at the boundaries of its scan, and its
//! `Comm.EnipMessage` blocks run beside it. What their links recorded goes into the event store.

use trust_runtime_services::events::EnipRecord;

use super::CompiledRuntime;
use crate::debug::RuntimeEvent;
use crate::error::RuntimeError;

impl CompiledRuntime {
    /// Registers and starts the EtherNet/IP connection `connection`, whose points bind this
    /// program's globals (specification 50 §5 items 3 and 4).
    ///
    /// # Errors
    ///
    /// [`RuntimeError::InvalidConfig`] for a point the program does not hold, whose type no tag
    /// takes, or whose quality global is not a `Comm.PointQuality`, naming the point; and
    /// [`RuntimeError::IoTransport`] for a connection whose worker does not start.
    pub fn start_enip_connection(
        &mut self,
        connection: &crate::enip::EnipConnection,
    ) -> Result<(), RuntimeError> {
        let failed = |why: &dyn std::fmt::Display| {
            format!("EtherNet/IP connection '{}': {why}", connection.name)
        };
        let bindings = crate::enip::resolve(self, &connection.points)
            .map_err(|why| RuntimeError::InvalidConfig(failed(&why).into()))?;
        let (bridge, worker) = crate::enip::start(connection.clone(), bindings)
            .map_err(|error| RuntimeError::IoTransport(failed(&error).into()))?;
        self.enip.add_connection(bridge, worker);
        Ok(())
    }

    /// Closes the session of every `Comm.EnipMessage` block: the resource stopped or restarted, and
    /// each block connects anew once the program calls it again (specification 50 §6 item 6). The
    /// cyclic connections go on, as the clients of the other protocols do.
    pub(super) fn reset_enip_messages(&mut self) {
        self.enip_messages.reset();
        self.record_enip_events();
    }

    /// The program's `Comm.EnipMessage` blocks, for a test that holds their workers (specification
    /// 50 §7 item 4).
    #[cfg(test)]
    pub(in crate::runtime) fn enip_messages_mut(
        &mut self,
    ) -> &mut super::super::enip_message_subsystem::EnipMessageSubsystem {
        &mut self.enip_messages
    }

    /// Hands what the EtherNet/IP links recorded outside a scan to the event store at the current
    /// logical time (specification 50 §8 item 2).
    pub(super) fn record_enip_events(&mut self) {
        let mut records = self.enip.take_records();
        records.extend(self.enip_messages.take_records());
        self.push_enip_records(records);
    }

    /// Puts `records` into the event store at the current logical time.
    fn push_enip_records(&self, records: Vec<EnipRecord>) {
        if let Some(debug) = &self.debug {
            for record in records {
                debug.push_runtime_event(RuntimeEvent::Enip {
                    record: Box::new(record),
                    time: self.current_time,
                });
            }
        }
    }
}

impl Drop for CompiledRuntime {
    /// The runtime shuts down: each cyclic connection ends its session, and what its link counted
    /// and the end of its session reach the event store before the connection goes, so that
    /// nothing is lost (specification 50 §5 item 7, §8 item 2).
    fn drop(&mut self) {
        let records = self.enip.shutdown();
        self.push_enip_records(records);
    }
}
