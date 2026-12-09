### Fixed

- Devices & Connections writes the connection that its inspector shows. With two connections of
  one protocol, such as two Modbus TCP devices, **Save**, **Enable** and **Apply to running
  runtime** of the second wrote over the first, and **Disable** and **Remove** were refused.
- Adding a device in Devices & Connections for a protocol that already had one, such as a second
  Modbus TCP device, wrote the new device over the existing one. It is now added beside it.
- The settings form of another runtime's connection in Devices & Connections no longer writes
  into the open project's files. **Save** wrote that runtime's settings over a connection of the
  open project, and **Apply to running runtime** sent them to the project's runtime. The form now
  says that the connection belongs to another runtime and changes nothing.
