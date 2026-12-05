### Added

- An HMI binding can name a property of a function block or class instance whose GET only returns
  one of the variables its block declares, also a property the block inherits: `trust-runtime hmi
  check` and a deployment's binding check accept it as the runtime does. The binding reads that
  variable, and writes it when the SET that a write of the property reaches is the same block's and
  only assigns it.

### Fixed

- A derived function block's inherited property is read and written by name, as its own properties
  are (`ctl eval`, the HMI); a property that the block declares again with a GET that computes is
  no name.
- The HMI no longer writes a class's constant, or the variable of a class's property without a SET
  that only assigns it; such a write binding is an error, as it was for a function block. A
  property that the HMI can only read is named so ("is a property the HMI can only read") instead
  of "is a constant", also one whose SET a derived block declares again, whose code a write would
  go around.
