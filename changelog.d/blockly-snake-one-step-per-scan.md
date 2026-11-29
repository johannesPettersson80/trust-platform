### Fixed

- The Blockly snake example (`examples/blockly/snake-simple-v2`) looped inside its first scan until the runtime stopped
  it with an execution-limit fault, and it never lit `%QX0.7`. It now takes one step per scan: one lit output walks from `%QX0.0` to `%QX0.7` and
  back, one place every ten scans of its 20 ms task. Its README names the files the folder holds and the blocks that
  the converter translates into Structured Text.
