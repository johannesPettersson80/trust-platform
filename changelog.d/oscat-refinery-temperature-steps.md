### Fixed

- OSCAT example `refinery_temperature_conditioning` takes the median of three good thermocouples, holds the
  output with bad quality when too few are good, accepts a real step on its third scan, and marks a broken
  thermocouple (32767) bad with a new `TcQuality`. Its spike filter stuck after any real change, and it passed
  0 °C on after a failed vote.
