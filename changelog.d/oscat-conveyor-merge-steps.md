### Fixed

- The OSCAT example `warehouse_conveyor_merge_mediator` checked a fixed priority in every scan, so a carton crossing
  the merge was cut off as soon as a lane before it in the order had one, and the last lane got nothing while the
  others had cartons; its granted count counted scans, not cartons; its jam count showed only the lanes jammed in that
  scan; and the OOP program set the merge up in every scan and passed it no jams. Both projects now hold a grant until
  the carton has passed the photo-eye after the merge, wait a gap of 0.5 s, serve the ready lanes in turn, pass over a
  jammed lane, stop the release while the outfeed stops without losing the grant, and count each lane's cartons and
  each jam once. New inputs carry the lanes' jams (`%IX0.4` to `%IX0.6`) and the photo-eye after the merge (`%IX0.7`);
  the lanes' inputs and outputs are renamed `LaneNWaiting` and `LaneNRelease`, and the safe state stops all three
  releases. New multi-cycle tests at the task's 50 ms send cartons through, with every cycle worked out by hand.

### Changed

- The OSCAT example `warehouse_conveyor_merge_mediator` walks through both of its projects step by step, with the
  output of real test runs. The two short READMEs of its projects are gone.
