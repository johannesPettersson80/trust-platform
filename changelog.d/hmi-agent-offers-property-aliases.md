### Fixed

- The HMI agent's context (`hmi_get_context`) now offers the properties of a function block or
  class that the program keeps as aliases of a variable, as the HMI Builder's variable picker does.
  The runtime's variable tree lists each property with its instance's members. It has the type of
  its variable, and it can be written only where the binding checks allow a write. A property
  marked `{attribute 'hide'}` is left out, as a hidden variable is.
