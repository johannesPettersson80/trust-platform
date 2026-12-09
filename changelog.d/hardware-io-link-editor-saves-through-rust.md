### Fixed

- The Web IDE's Hardware tab saves an MQTT, Modbus/TCP or EtherCAT link in the IDE that a runtime
  serves: every such save was refused, with `Save failed: invalid json`.
- A save of such a link no longer enables a driver that was disabled, as Devices & Connections'
  Disable leaves one, and no longer writes `io.toml` in the browser. It goes through the I/O
  configuration route, in a runtime's IDE and in the standalone IDE, which keeps each driver's
  `enabled` and stored secrets and refuses an enabled driver whose values the runtime refuses, with
  the driver's reason. A field left empty takes the driver's default, or is refused where the driver
  needs it (specification 11, Unified Web IDE hardware and settings interaction contract).
- The link editor saves only the fields that you change. A field that it only showed was written
  as shown, so a Modbus/TCP unit 0 became 1, and an `mqtts://` broker without `tls` got
  `tls = false`, which the runtime refuses. Settings shows the link's saved values, where it kept
  the ones that it had read first and its next save was refused as a conflict, and a second press
  of Save while the first save runs no longer reports a conflict.
