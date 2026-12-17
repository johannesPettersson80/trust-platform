### Fixed

- `trust-runtime run` and `trust-runtime simulate` log the seed that a simulation runs with, as the
  line `simulation_seed` before the first cycle, so that a run with `seed = "random"` can be run
  again with the seed that it chose. Before, only the plant status and the trace gave it.
  `trust-runtime simulate` writes the line on its standard error, which carries its log.
