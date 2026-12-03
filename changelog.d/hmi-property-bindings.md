### Added

- An HMI binding can name a property of a function block or class instance whose GET only returns
  one of its variables, also a property the block inherits: the HMI Builder and `trust-runtime hmi
  check` accept it as the runtime does, read that variable and write it when the property's SET only
  assigns it.

### Fixed

- A derived function block's inherited property is read and written by name, as its own properties
  are (`ctl eval`, the HMI); a property that the block declares again with a GET that computes is
  no name.
- The HMI no longer writes a class's constant or a property without a SET; such a write binding is
  an error in the HMI Builder ("is a constant", "is a read-only property").
