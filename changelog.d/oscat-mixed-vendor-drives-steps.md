### Fixed

- OSCAT example `mixed_vendor_vfd_adapter` reads each maker's documented status bits (ABB Drives bits 2 and 3,
  Danfoss FC bits 11 and 3, PROFIdrive ZSW1 bits 2 and 3) instead of invented ones, counts a trip as a fault
  whether the cell runs or not, and runs the drives only without one. It gains the status words (`%IW4` to
  `%IW8`), a run command (`%QX0.1`) and a speed reference (`%QW2`).
