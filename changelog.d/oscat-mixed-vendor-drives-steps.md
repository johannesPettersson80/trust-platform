### Fixed

- The OSCAT example `mixed_vendor_vfd_adapter` read its Danfoss and Siemens drives with invented bits, which its own
  comments called a normalized test profile: Danfoss bit 8, speed = reference, for running, Danfoss bit 1, drive
  ready, for a fault, and Siemens bit 10, a speed comparison, for running. It looked at faults only while the drives
  were told to run, its OOP stop pretended that a drive had stopped, and its program never read a status word at all.
  Both projects now read each maker's documented bits (ABB Drives profile bits 2 and 3, Danfoss FC profile bits 11 and
  3, PROFIdrive ZSW1 bits 2 and 3), count a tripped drive as a fault whether the cell runs or not, and let the drives
  run only without a fault. The OOP adapters share a base that takes running and faults from the status word alone.
  New inputs carry the three status words (`%IW4` to `%IW8`), new outputs the run command (`%QX0.1`) and the speed
  reference (`%QW2`), and the safe state stops the drives. New multi-cycle tests play the drives with their makers'
  real words.

### Changed

- The OSCAT example `mixed_vendor_vfd_adapter` walks through both of its projects step by step, with the output of real
  test runs. The two short READMEs of its projects are gone.
