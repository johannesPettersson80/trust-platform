### Fixed

- A simulated plant takes a program variable of a bit-string type (`BYTE`, `WORD`, `DWORD`,
  `LWORD`) as a symbolic command source or feedback target, as the unsigned integer of its width,
  as it already did at an address; such a plant faulted at its first step (specification 46
  §13.1–13.2).
