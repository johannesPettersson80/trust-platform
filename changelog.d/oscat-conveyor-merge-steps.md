### Fixed

- OSCAT example `warehouse_conveyor_merge_mediator` holds a grant until the carton has passed the merge,
  serves the ready lanes in turn, passes over a jammed lane and counts cartons, not scans; it cut cartons off
  and starved the last lane. It gains jam inputs (`%IX0.4` to `%IX0.6`) and an outfeed photo-eye (`%IX0.7`),
  and its lane I/O is renamed `LaneNWaiting` and `LaneNRelease`.
