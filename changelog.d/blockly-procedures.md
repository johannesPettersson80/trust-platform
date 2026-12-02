### Added

- Blockly: the Functions category becomes Structured Text. A procedure, with or without a result, is a private
  method of the generated function block, so it reads and writes the program's variables and may call itself; its
  calls name their arguments, a parameter takes the type of the values its calls pass, and `if return` leaves it. A
  parameter that the procedure changes arrives as `<name>_in`, as Structured Text does not let a procedure change its
  input. Before, each became a comment and a warning.
  `examples/blockly` gains a traffic light whose one procedure sets its three lamps, tested.
