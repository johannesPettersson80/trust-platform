### Fixed

- The OSCAT example `chemical_dosing_command` walks through both of its projects step by step, with the output of
  real test runs: each dose a command object behind one interface, and the memento of the state before it. Its OOP
  program dosed chlorine in every 100 ms scan while the operator held the enqueue and execute commands, and its
  pump start stayed on after a dose until the next execute; it now queues and doses once per press, and the pump
  start is a pulse of one scan. Its reject lamp lit for an execute with nothing queued; it now lights for a refused
  dose only. Its classic scheduler kept a refused dose queued, so it ran at the next execute, counted a rejection
  in every call while refused and another for an empty queue, used command ids other than the OOP version's, and
  its program dosed in every scan. Both programs set their objects up once. The two short READMEs of its projects
  are gone.
