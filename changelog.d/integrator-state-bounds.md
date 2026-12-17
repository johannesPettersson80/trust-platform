### Fixed

- A simulated `integrator` plant takes the `state_minimum` and `state_maximum` of specification 46 in its
  `[plants.parameters]`, which Plant Properties offers as Minimum state and Maximum state: the runtime refused both
  keys, so a project that set either did not load. The state that each plant step completes is now held within them,
  so that a tank's level stops at its full height and falls again in the first step after its inflow turns. A minimum
  above the maximum, or a first state outside them, is refused with what is wrong.
