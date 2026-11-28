### Fixed

- The OSCAT example `booster_commissioning_decorator` walks through both of its projects step by step, with the
  output of real test runs: the simulation decorator around the pressure source and the loopback decorator around
  the pump, behind which the same control code runs on the rig and on the plant. Its loopback left a real pump
  running that ran when loopback started, as no later stop reached it, in both versions; loopback now holds the
  real pump stopped. Its classic test asserted nothing a defect could break; it now checks the loopback and the
  live path. Both programs set their objects up once. The two short READMEs of its projects are gone.
