### Added

- An HMI binding can name a property of a function block or class instance whose GET only returns a variable
  that its block declares or inherits; the binding reads that variable, and writes it where the property's SET
  only assigns it. `ctl eval` and the debugger read such a property as that variable too.

### Fixed

- A derived function block's inherited property is read and written by name, as its own properties are.
- The HMI no longer writes a class's constant, or a property without a SET that only assigns its variable;
  such a write binding is an error, and one that the HMI can only read is named "is a property the HMI can
  only read".
