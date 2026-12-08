### Fixed

- OSCAT example `tunnel_oven_strategy_observer` heats its zone with OSCAT's PID to the profile's setpoint,
  cuts the heat while the overtemperature switch is open and publishes one event per opening; it settled far
  below its setpoint and published an event in every scan. Its safe state sets the heat to 0.
