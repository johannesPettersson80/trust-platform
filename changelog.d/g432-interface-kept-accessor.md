### Fixed

- A function block that implements an interface may declare a base's property again with only the accessor
  that it changes; the kept accessor counts for the interface, unless it is `PROTECTED` or `PRIVATE` in the
  base. Such a block was refused as not matching the interface.
