### Changed

- Runtime names are unique in Devices & Connections: Add a runtime refuses a name that a runtime of
  the panel already has, in any letter case (specification 25 §5.1).
- The side panel's target picker names a runtime as Devices & Connections names it. Two runtimes
  that report the same name are each followed by where they run, such as
  `Line 3 (192.168.0.10:18080)` or `Line 3 (this computer)`, in the picker and in the panel, and
  never by a socket path.
- Every runtime in the Target picker has its own name, since a project can have several: the
  project's own runtime is no longer `This project's runtime` but has the name Devices &
  Connections gives it, else the resource name of its `runtime.toml`, else its folder's name
  (specification 25 §5.1).
- `Connect existing runtime` in Devices & Connections has a `Runtime name (optional)` field again. The
  name is kept for this workspace, so the Target picker shows it after VS Code restarts and while
  Devices & Connections is closed (specification 25 §5.1).
