### Fixed

- The OSCAT example `refinery_temperature_conditioning` took the mean of the first two good thermocouples, so a drifting
  sensor 1 pulled the value along while sensor 3 was ignored; its spike filter, once it had rejected a step, never let
  go, so after any real change the value stayed stuck; it passed 0 °C on after a failed vote and 0 or 400 °C after a
  value out of range; and its program called every thermocouple good and set the pipeline up in every scan. Both
  projects now take the median of three good sensors and the mean of two, hold the output with the quality bad when
  fewer are good or the value is out of range, hold a step of more than 25 K for two scans and accept it on the third,
  and smooth the value they track in every scan; a new function `TcQuality` marks the card's 32767, a broken
  thermocouple, bad. New multi-cycle tests drift a sensor, throw in a spike, make a real step, lose two sensors and go
  out of range, with every value worked out by hand.

### Changed

- The OSCAT example `refinery_temperature_conditioning` walks through both of its projects step by step, with the
  output of real test runs. The two short READMEs of its projects are gone.
