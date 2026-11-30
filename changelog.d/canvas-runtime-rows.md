### Changed

- Devices & Connections canvas: a runtime's node and inspector now word its state and rows as the panel does, from
  the runtime's `status` answer, which the canvas now asks for. A runtime whose program runs reads `Running`, a
  stopped one `Stopped` and one held at a breakpoint `Paused` (all read `Connected` before). The inspector adds the
  runtime's address and its container, and `Connections`, which counts all of the runtime's connections also while a
  protocol filter hides some, replaces `Endpoints`. The simulator's mode still names its speed while it runs,
  `Simulation ×10`.
