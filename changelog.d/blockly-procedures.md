### Added

- Blockly: the Functions category becomes Structured Text. Each procedure is a private method of the generated
  function block, which may use the program's variables and call itself; `if return` leaves it, and a
  parameter that it changes arrives as `<name>_in`. `examples/blockly` gains a traffic light built on one
  procedure.
