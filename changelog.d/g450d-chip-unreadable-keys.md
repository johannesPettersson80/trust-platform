### Security

- A chip whose list of trusted keys holds a key that its firmware cannot read, such as a later
  firmware's key form, now admits no program and names the key, as a computer whose `device.toml`
  cannot be read admits none. It used to skip the key, which left it trusting fewer signers than
  its owner set, and with every key skipped it checked no signature at all.
- A chip whose firmware cannot read its newest settings record, such as one that a later firmware
  stored, no longer goes back to the older record, whose control token or trusted keys its owner
  may have replaced. It keeps the record's control token, starts with no network, admits no
  program, and `device-get` says why without showing any stored value.
- A chip whose flash cannot read a sector of its settings no longer takes the sector as erased,
  which could leave it with no trusted keys, checking no signature. It admits no program and names
  the sector, and `ctl device-set` writes the sector again.
