### Fixed

- **EtherNet/IP and S7 after a controller restart.** A connection that only writes now notices
  when the controller goes away, reconnects and sends the program's values again even if they
  have stayed the same, without waiting for another scan. Both drivers also reconnect if
  bytes arrive while no request is outstanding.
- **EtherNet/IP commands.** A value such as `NaN` now cancels a waiting write, so the controller
  no longer gets a command the program took back. The point keeps `BadInput` until the
  controller accepts a finite value.
- **EtherNet/IP strings.** Reading a tag into a shorter `STRING` no longer writes the shortened
  text back to the controller.
- **EtherNet/IP readings.** Only a `Good` reading updates a global. Changing a global's type
  or limits, including those of an array's elements, drops the old reading and cancels any
  waiting write. An old reading outside the new limits could stop the PLC.
- **EtherNet/IP at program start.** A value written by a tool or the HMI before the first scan
  now reaches the controller even when the point also reads the tag.
