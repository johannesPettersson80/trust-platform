### Added

- Blockly: the `TON` block of PLC Timers and the `CTU` block of PLC Counters become Structured Text. Each calls the
  timer or counter that its name names, which keeps its state from scan to scan, and the variable in `Q` gets the
  output. `PT` counts milliseconds, and the block now says so; a negative preset counts as zero, as the timer reads it.
  Before, each became a comment and a warning.
  `examples/blockly` gains an LED blink with a timer and a press counter with a counter, both tested.

### Fixed

- The Blockly guide's quickstart opened `examples/blockly/simple-led-blink.blockly.json`, which did not exist; the
  example now does, and the guide's figure no longer shows a timer whose `Q`, once TRUE, toggles the LED at every scan.
