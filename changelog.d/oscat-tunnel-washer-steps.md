### Fixed

- The OSCAT example `tunnel_washer_chain` had no way to release a clean batch: its chain sent every batch the
  automatics did not fix to the operator, and rejected it when nobody was there; it decided in every scan, counting a
  reject in every one, and read a fixed rinse conductivity in place of a measurement. Both projects now put a release
  at the head of the chain, decide each batch once on the rising edge of a new `BatchDone` input (`%IX0.1`), and
  count each decision once; the rinse conductivity comes from a new input (`%IW6`), each decision has its own
  output (new `ReleaseOut`, `RinseOut` and `HoldOut`, `%QX0.2` to `%QX0.4`), and the safe state stops the dosing pump.
  A new multi-cycle test puts five batches through, one for each decision.

### Changed

- The OSCAT example `tunnel_washer_chain` walks through both of its projects step by step, with the output of real
  test runs. The two short READMEs of its projects are gone.
