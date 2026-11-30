### Added

- Blockly: the Functions category becomes Structured Text. A procedure, with or without a result, is a private
  method of the generated function block, so it reads and writes the program's variables and may call itself; its
  calls name their arguments, and `if return` leaves it. Before, each became a comment and a warning.
  `examples/blockly` gains a traffic light whose one procedure sets its three lamps, tested.
