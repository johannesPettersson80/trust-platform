### Added

- Blockly: the math blocks become Structured Text: `square root`, `absolute`, `-`, `ln`, `log10`, `e^`, `10^`,
  the trigonometry (in degrees, as in Blockly), the constants π, e, φ, √2 and √½, `round`, `round up` and
  `round down` (to an `INT`; `round` takes 2.5 to 2 as IEC 61131-3 does, or to 3 under the CODESYS profile),
  and `is even`, `is odd`, `is whole`, `is positive`, `is negative` and `is divisible by`. ∞, a `REAL` in an
  integer test and a divisor of 0 still give a warning. `examples/blockly` gains a sine-wave level with a
  high-level lamp.

### Changed

- Blockly: a number with a decimal point or an exponent becomes a `REAL` literal (`REAL#2.5`, `REAL#1.0e-7`).
