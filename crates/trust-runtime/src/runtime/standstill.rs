//! What a protocol client keeps back while the program stands still, stopped or faulted (specification 11,
//! "Points that are read and written").

/// Whether a connection keeps back what the program wrote before. A device that connects while the program is
/// stopped or faulted may have been started again, and it gets nothing until the program runs another scan. A
/// pause is no standstill.
#[derive(Debug, Clone, Default)]
pub(crate) struct Standstill {
    stopped: bool,
    keeps_back: bool,
}

impl Standstill {
    /// The program stopped or faulted.
    pub(crate) fn begins(&mut self) {
        self.stopped = true;
    }

    /// The device is connected anew.
    pub(crate) fn connected(&mut self) {
        self.keeps_back = self.stopped;
    }

    /// A scan gave its values: whether something was kept back until now.
    pub(crate) fn ends(&mut self) -> bool {
        self.stopped = false;
        std::mem::take(&mut self.keeps_back)
    }

    /// Whether the device gets nothing yet.
    pub(crate) const fn keeps_back(&self) -> bool {
        self.keeps_back
    }
}
