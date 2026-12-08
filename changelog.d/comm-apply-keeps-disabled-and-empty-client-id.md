### Fixed

- Devices & Connections keeps an MQTT broker's empty client ID (`client_id = ""`, which asks the
  broker to assign one) when a connection is saved with its client ID field empty, as the Web IDE's
  saves do. Before, the save left it out, so the runtime named its session itself. A field that
  holds only spaces keeps the empty client ID too.
- An edit of a disabled I/O connection in `io.toml` (Modbus, MQTT and the other I/O drivers) from
  the command line, `trust-runtime comm apply --action edit`, now keeps it disabled instead of
  enabling it. Devices & Connections' **Enable** still turns a disabled connection back on
  (specification 11, communication apply).
- `trust-runtime comm apply` refuses an `--instance-id` that is not `<protocol>:<index>`. Before,
  an edit with `--instance-id 1` changed the protocol's first connection.
