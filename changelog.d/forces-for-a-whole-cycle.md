### Fixed

- A force that is set, changed or released while a cycle runs counts from the next cycle on, so that one set
  of forces holds from a cycle's inputs to its outputs. It counted from the middle of the running cycle, and
  the replay of a recording then gave other outputs than the recording (specification 10 §4.7).
- If the program refuses a new value for a forced variable or address, the earlier force stays in effect.
  The refusal used to remove it.
- A replay applies overlapping forces in the order they held, including a force that was released and set
  again. The flight recorder keeps each force's own value even while another force overrides it.
