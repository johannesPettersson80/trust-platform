### Fixed

- The EtherCAT driver notices a terminal that has no power, was taken out or left the state Operational: the
  exchange fails with the terminal's name and position, and `on_error` decides what follows. The inputs kept
  their last values and the outputs were reported as written.
