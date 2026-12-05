### Fixed

- A function block that implements an interface may declare a base's property again with only the accessor it
  changes, and the accessor it keeps from the base counts for the interface. Such a block was refused with "property
  'Kp' does not match interface 'IGain' signature", although a read or a write through the interface reaches the
  kept accessor. A kept accessor that is `PROTECTED` or `PRIVATE` in the base is refused, since every user of the
  interface can call it.
