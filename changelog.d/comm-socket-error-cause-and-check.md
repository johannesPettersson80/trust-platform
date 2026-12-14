### Added

- Devices & Connections shows a socket block's latest error with its cause, such as `Refused`, and
  what to check, such as `nothing listens on that port of the host: whether the device's server for
  that protocol is switched on, and whether the port is right` (specification 49 §7). A block keeps
  the cause of its latest error after it recovers, as it keeps the error's text, and
  `fleet.topology` gives both in the block's `live` payload as `cause` and `check`.
