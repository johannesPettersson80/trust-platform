### Changed

- Each global can have only one point in `ads.toml` and only one in `opcua_client.toml`. The
  runtime now rejects a second point anywhere in the file, ignoring case and a leading
  `global.` in `var`. If two points bind `Speed` and `global.speed`, remove one of them.

### Fixed

- An OPC UA or ADS point that is read and written (`read_write`) no longer puts the device's old value
  back over a change or sends the same command in every scan. The runtime sends the newest value once
  and skips any value replaced before it could be sent, so hold a command that must reach the device
  until the device answers it.
- A tool or the HMI can change a shared OPC UA, ADS or EtherNet/IP point between scans or before the
  first scan without losing the change to the device's old value.
- After an online change an OPC UA or ADS point drops any waiting command if its variable changed type.
- A restart with `cycle.step` drops commands still waiting on shared points from the previous run.
- The start of a program no longer writes the declared or retained values of such points over the device's. The
  device's value counts until the program, a tool or the HMI changes the point.
- OPC UA and ADS connections go on when the computer's clock is set back. The values of an OPC UA server were
  dropped until the clock had caught up, while the point showed `Good`, and a lost connection waited as long for
  its next attempt.
- One value that an OPC UA server refuses faults its own point only, with the server's reason. Every point that
  was written with it got the fault. Each point the server refuses to monitor shows the reason until the
  server agrees to monitor it, even if it accepts a write.
- A bad report from an OPC UA node no longer hides a later good value from another node.
- The OPC UA client keeps the latest report for every point, even when more than 256 points
  change between turns of the worker. Two points that read the same node now both get its value.
- When an OPC UA server limits a command (`GoodClamped`), the point shows the value the server reports
  and says that the server took another value.
- Cycle traces keep the sign of zero when ADS or OPC UA changes a `REAL` or `LREAL`, including in an array.
- A device that connects while the program is stopped or faulted no longer gets the commands that the program
  gave before. It gets the program's values with the next scan. This holds for ADS, OPC UA, EtherNet/IP and S7.
- An ADS point that is only written (`write`) gives the device the program's value again after each new
  connection, as an EtherNet/IP and an S7 point do. A TwinCAT that was started again kept its own value until the
  program's next change, and the point stayed `Stale`.
