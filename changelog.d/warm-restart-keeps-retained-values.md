### Fixed

- A warm `restart` keeps the `RETAIN` variables' current values, as IEC 61131-3 says, on a computer and a
  chip; it gave them the retain file's last save, losing every change since. The retain file stays the source
  of a warm start after a stop or power loss.
- On a computer, a cycle recording ends at a `restart`, with the reason `restarted`, as on a chip.
