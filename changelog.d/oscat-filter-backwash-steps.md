### Fixed

- OSCAT example `filter_backwash_template` runs its backwash by its own clock from a start command (new inputs
  `StartBackwash`, `%IX0.0`, and `FlowOk`, `%IX0.1`; `FilterType` moves to `%IW2`), ends the rinse on smoothed
  turbidity, and faults on a loss of flow. It read an elapsed time that nothing counted.
