### Security

- A chip whose trusted keys include one that its firmware cannot read admits no program and names the key; it
  skipped the key, and with every key skipped it checked no signature.
- A chip that cannot read its newest settings record no longer falls back to an older one, whose token or keys
  may have been replaced: it starts without network, admits no program, and `device-get` says why.
- A chip that cannot read a flash sector of its settings admits no program and names the sector, which `ctl
  device-set` writes again; it took the sector as erased.
