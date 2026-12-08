### Fixed

- PLCopen Motion: `MC_Power` with `Enable` FALSE switches the virtual axis off: `Status` goes FALSE, the axis
  goes Disabled and every move ends with `CommandAborted`. The axis stayed powered, so a program that removes
  power on a fault did not fail closed.
