### Fixed

- The OSCAT example `filter_backwash_template` took the backwash's elapsed time as an input word that nothing
  counted, fixed its flow input at TRUE, and the OOP version ended the rinse on the raw turbidity while it filtered
  the turbidity only for show. Both projects now run the sequence by their own clock from a start command (new inputs
  `StartBackwash`, `%IX0.0`, and `FlowOk`, `%IX0.1`; `FilterType` moves to `%IW2`), end the rinse on the turbidity
  smoothed over 5 s, and stop in a fault on a loss of flow until the next start; the safe state shuts both valves.
  New multi-cycle tests run whole backwashes of a sand and a carbon filter and a loss of flow.

### Changed

- The OSCAT example `filter_backwash_template` walks through both of its projects step by step, with the output of
  real test runs. The two short READMEs of its projects are gone.
