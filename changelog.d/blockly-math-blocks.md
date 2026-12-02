### Added

- Blockly: the math blocks `square root`, `absolute`, `-`, `ln`, `log10`, `e^` and `10^`, the trigonometry, the
  constants π, e, φ, √2 and √½, `round`, `round up` and `round down`, and the tests `is even`, `is odd`, `is whole`,
  `is positive`, `is negative` and `is divisible by` become Structured Text. The trigonometry counts degrees, as
  Blockly does. The roundings give an `INT`, and `round` takes a half to the even neighbour (2.5 becomes 2; 3 under
  the CODESYS profile), as IEC 61131-3 rounds every real number it converts to an integer. Before, each became a
  comment and a warning. `is prime`, ∞, `is even`, `is odd` or `is divisible by` of a `REAL`, and `is divisible by` an
  empty divisor or 0 still do, as Structured Text has no expression for the first two, `MOD` takes integers, and
  `MOD` by zero faults. `examples/blockly` gains a sine-wave level with a high-level lamp, tested.

### Changed

- Blockly: a number with a decimal point or an exponent becomes a `REAL` literal in the generated Structured Text
  (`REAL#2.5`, `REAL#1.0e-7`), so that arithmetic of such numbers stays a `REAL` and `1e-7` is a valid literal.
