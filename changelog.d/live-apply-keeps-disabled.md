### Fixed

- **Apply to running runtime** in Devices & Connections no longer turns on a disabled I/O
  connection. It now applies the form's values as an edit, which keeps the connection disabled, as
  the form's Save does, and the form still offers **Enable** afterwards. Before, it enabled the connection, and the runtime started it at its next
  start. Only **Enable** turns a disabled connection on.
