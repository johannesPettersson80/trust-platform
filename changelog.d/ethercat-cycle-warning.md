### Fixed

- An EtherCAT driver's cycle-time warning (`cycle_warn_ms`) ends with the next timely read or write, and
  neither it nor a failed read leaves a stop's safe state unconfirmed. One slow exchange degraded the driver
  for good, so `shutdown` ended `Faulted` and `shutdown --exit` with status 1.
