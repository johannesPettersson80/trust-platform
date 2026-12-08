### Fixed

- PLCopen motion: `MC_GearIn`, `MC_CamIn` and `MC_GearInPos` move the slave in a program, on the axes that the
  single-axis blocks move; they kept an axis model of their own, so the slave never moved. A coupling follows
  the axis state rules (refused on a Disabled, ErrorStop or stopped slave, ended by a power off, a stop, an
  axis error or a move), keeps the slave inside its software limits, and `MC_GearIn` shows `InGear` from its
  first call.
