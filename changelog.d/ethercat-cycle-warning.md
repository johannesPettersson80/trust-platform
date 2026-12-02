### Fixed

- An EtherCAT driver's cycle-time warning (`cycle_warn_ms`) now ends with the next read or write of its kind within the
  warning time, and it no longer leaves the safe state of a stop unconfirmed; neither does a read's failure. Before,
  one slow exchange, as on a busy computer, left the driver degraded for good, so `shutdown` ended the resource
  `Faulted` and `shutdown --exit` ended the process with status 1.
