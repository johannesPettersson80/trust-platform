### Added

- The example `fault_trace`: a dosing pump's controller faults when its stroke sensor breaks. Its README saves
  the fault's trace with `trust-runtime ctl fault-trace`, replays it with `trust-dev replay` and checks a fix
  against it; its machine test runs in CI.
