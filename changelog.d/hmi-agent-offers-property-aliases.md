### Fixed

- The HMI agent's context (`hmi_get_context`) offers the properties that the program keeps as aliases of a
  variable, as the variable picker does, with the variable's type, writable only where the binding checks
  allow it; a property marked `{attribute 'hide'}` is left out.
