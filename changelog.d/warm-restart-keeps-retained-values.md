### Fixed

- A warm `restart` of a running, paused or faulted program gave its `RETAIN` variables the values of
  the retain file's last save, so every change made since that save was lost. The variables now
  keep the values they hold, the values they had when the restart stopped the program, as IEC
  61131-3 §6.5.6.1 says, on a computer and on a chip (specification 11 §6.7). The retain file stays
  the source of a warm start after a stop or a power loss.
- On a computer, a cycle recording (`ctl record`) that runs when a `restart` is requested now ends
  there, with the reason `restarted`, as it does on a chip (specification 48 RU-59). It went on
  across the restart, so its cycles ran on from the old program's into the restarted one's as if
  no restart had happened.
