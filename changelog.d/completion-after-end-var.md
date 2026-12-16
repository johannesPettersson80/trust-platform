### Fixed

- Completion on the first line of a program, function block, function or method body, right after the last
  `END_VAR`, now offers statements and the POU's variables, also while the body has no statement yet. Before, it
  offered the keywords of a VAR block, so Ctrl+Space on the first line of a new body showed none of the variables.
