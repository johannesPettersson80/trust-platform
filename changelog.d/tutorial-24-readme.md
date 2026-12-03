### Changed

- Tutorial 24's README (`examples/tutorials/24_hmi_alarms`) teaches the tank example's alarms step by step in the
  runtime display, with the values of a real run: how the program declares them with the Alarm library and its own
  rise detection, acknowledging, shelving and unshelving the high-level alarm, the high-high trip in Manual and its
  first out, the drain to the low-level alarm (22.5 s by the tank's mass balance), the reset, and the event log. Its
  "Try it yourself" takes an alarm out of service as an engineer, adds a comment, and lifts the rise alarm's
  suppression in Auto.
