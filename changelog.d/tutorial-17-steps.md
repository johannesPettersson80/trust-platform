### Fixed

- Tutorial 17's composed I/O example used a Modbus/TCP block beside a raw MQTT topic, which overwrite each
  other's inputs; it now uses Modbus/TCP points and an MQTT mapping.
