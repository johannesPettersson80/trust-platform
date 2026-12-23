### Fixed

- A variable of a subrange at a process-image address, such as `Drive AT %QW0 : INT (-5..20)`, shows its
  number and its type in the I/O view; -3 was shown as `Word(65533)`. A variable of a subrange that an
  MQTT mapping names is exchanged as its number; it stopped the PLC at its first scan (specification 44
  §5.8).
