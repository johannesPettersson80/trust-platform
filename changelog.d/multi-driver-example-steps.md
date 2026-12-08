### Fixed

- The multi-driver example's Modbus/TCP and MQTT drivers both filled the input image from its first byte, so
  the MQTT driver overwrote the Modbus input. It now runs a conveyor drive from both sides without overlap,
  and its README walks through a run against both, with what a stop writes; CI runs it.
