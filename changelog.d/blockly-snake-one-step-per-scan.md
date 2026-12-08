### Fixed

- The Blockly snake example (`examples/blockly/snake-simple-v2`) looped in its first scan until an
  execution-limit fault. It now takes one step per scan, walking one lit output from `%QX0.0` to `%QX0.7` and
  back.
