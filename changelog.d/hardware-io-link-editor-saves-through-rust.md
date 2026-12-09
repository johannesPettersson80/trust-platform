### Fixed

- The Web IDE's Hardware tab saves an MQTT, Modbus/TCP or EtherCAT link in the IDE that a runtime
  serves: every such save was refused, with `Save failed: invalid json`.
- A save of such a link no longer enables a driver that was disabled, as Devices & Connections'
  Disable leaves one, and no longer writes `io.toml` in the browser. It goes through the I/O
  configuration route, in a runtime's IDE and in the standalone IDE, which keeps each driver's
  `enabled` and stored secrets and refuses a link that the runtime would refuse, with the driver's
  reason. A field left empty takes the driver's default, or is refused where the driver needs it
  (specification 11, Unified Web IDE hardware and settings interaction contract).
