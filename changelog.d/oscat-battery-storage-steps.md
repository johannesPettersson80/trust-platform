### Fixed

- OSCAT example `battery_energy_storage_facade` raises its fire alarm once per trip, not in every scan, and
  its OOP program enables the cabinet on the command's rising edge, not again while the command is held after
  a fire trip.
