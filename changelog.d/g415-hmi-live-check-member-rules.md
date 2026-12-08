### Fixed

- HMI Builder: the live problems and the variable picker follow the runtime's binding rules: a property whose
  GET only returns a variable can be read, and written where its SET only assigns it, and a refused write
  binding says why (`is an output of Pump`, `is a constant`, `is a property the HMI can only read`). The
  editor refused writes to every property and to a function block's public variable, and accepted a read of a
  computed property that the HMI could not show.
