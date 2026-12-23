### Fixed

- A force that is set, changed or released while a cycle runs counts from the next cycle on, so that one set
  of forces holds from a cycle's inputs to its outputs. It counted from the middle of the running cycle, and
  the replay of a recording then gave other outputs than the recording (specification 10 §4.7).
