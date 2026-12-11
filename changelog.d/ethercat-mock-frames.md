### Fixed

- The simulated EtherCAT bus (`adapter = "mock"`) takes an empty frame of `mock_inputs` in turn like the other
  frames, where it read it once and then dropped it from the turn. A frame with a character that is not a hex
  digit is refused with its place: a frame such as `"aé1"`, whose `é` is not ASCII, made the driver panic when
  it read its settings, and `"+1"` was read as the byte 1.
