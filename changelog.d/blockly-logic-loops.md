### Added

- More Blockly blocks become Structured Text: `and` and `or`, `not`, `else if` and `else`, `count with` (a `FOR` loop that
  counts down as Blockly does when its start is the greater), `break out` and `continue with next iteration` inside a
  loop, `change by` and comments. They became a comment with a warning before. A `count with` that counts by 0, or a
  `break out` outside a loop, stays a comment with a warning, since it is no Structured Text that ends.
