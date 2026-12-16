### Changed

- Runtime names are unique in Devices & Connections: Add a runtime refuses a name that a runtime of
  the panel already has, in any letter case (specification 25 §5.1).
- The side panel's target picker names a runtime as Devices & Connections names it. Two runtimes
  that report the same name are each followed by where they run, such as
  `Line 3 (192.168.0.10:18080)` or `Line 3 (this computer)`, in the picker and in the panel, and
  never by a socket path.
- The controller bar of the project's own runtime names the resource it runs before where it runs,
  for example `RESOURCE · on this computer` (specification 25 §6.1).
