### Fixed

- `examples/room_heating` no longer freezes while idle: its valve is interlocked closed while the room is not
  heated and its controllers track the equipment, so Start works after any wait. Its PLC code is what Create
  PLC code writes, which a test keeps current.
