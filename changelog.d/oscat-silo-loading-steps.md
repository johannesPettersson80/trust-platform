### Fixed

- OSCAT example `silo_loading_composite_mediator` gives a free line to the emptiest silo that asks, stops the
  feeder and purges the line for 10 s before switching, and keeps a silo full until it is below 85 %. Its
  diverter swung in the middle of a load. A new output drives the feeder (`%QX0.4`).
