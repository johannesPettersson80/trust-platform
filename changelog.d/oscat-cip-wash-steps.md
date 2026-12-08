### Fixed

- OSCAT example `cip_wash_state` washes again without a PLC restart, an abort holds until acknowledged on a
  new input (`%IX0.4`), each wash is counted, and the OOP program reacts to its inputs' rising edges.
