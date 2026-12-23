### Fixed

- A command that the program or the HMI gives through an OPC UA or an ADS point that is read and written
  (`read_write`) reaches the device exactly once. Until the device answered, its old value replaced the program's
  at every scan: a command that the program took back at once was never sent, one that it gave in every scan was
  sent again and again, and a value that a tool or the HMI wrote was lost, over EtherNet/IP too.
- The start of a program no longer writes the declared or retained values of such points over the device's. The
  device's value counts until the program, a tool or the HMI changes the point.
- OPC UA and ADS connections go on when the computer's clock is set back. The values of an OPC UA server were
  dropped until the clock had caught up, while the point showed `Good`, and a lost connection waited as long for
  its next attempt.
- One value that an OPC UA server refuses faults its own point only, with the server's reason. Every point that
  was written with it got the fault. A node that the server refuses to monitor shows the reason too; its point
  stayed at "connecting".
- An ADS point that is only written (`write`) gives the device the program's value again after each new
  connection, as an EtherNet/IP and an S7 point do. A TwinCAT that was started again kept its own value until the
  program's next change, and the point stayed `Stale`.
