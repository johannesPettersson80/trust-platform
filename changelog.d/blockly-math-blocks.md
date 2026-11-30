### Added

- Blockly: the math blocks `square root`, `absolute`, `-`, `ln`, `log10`, `e^` and `10^`, the trigonometry, the
  constants π, e, φ, √2 and √½, `round`, `round up` and `round down`, and the tests `is even`, `is odd`, `is whole`,
  `is positive`, `is negative` and `is divisible by` become Structured Text. The trigonometry counts degrees, as
  Blockly does, and `round` takes a half to the even neighbour (2.5 becomes 2), as IEC 61131-3 rounds every real
  number it converts to an integer. Before, each became a comment and a warning. `is prime` and ∞ still do, as
  Structured Text has no expression for them. `examples/blockly` gains a sine-wave level with a high-level lamp,
  tested.
