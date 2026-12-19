### Changed

- **Scan from** keeps connections and tag imports on the runtime you chose.
  On a new ADS device, **Choose tags** lets you browse without changing the
  project. Selecting the first tag saves the connection for that port.

- In VS Code, **Search for devices** previews USB and network equipment together on
  the **Devices & Connections** canvas. Choose what to keep. Add an empty computer
  before installing a runtime, or connect a controller that already runs truST.
- Existing runtimes appear automatically. **Edit** reveals empty slots with a plus
  for equipment, runtimes, connections and signals.
  Open a connection menu on each program without switching the run target.
  It shows the protocols that program supports and names the destination.
  A stopped managed runtime keeps its own project and saved connections.
- Connection cards show their names and protocols. The canvas distinguishes simulators,
  chip runtimes, I/O drivers, shared brokers, truST Mesh and truST Cloud connections.
- Connect an existing runtime by USB serial port. A controller that can only report
  status still shows its program and available I/O drivers.
- Siemens S7 and EtherNet/IP connections appear on the canvas from project configuration
  and live client reports, including EtherNet/IP message blocks.

### Fixed

- MQTT broker links follow the reporting driver. Stopped, degraded and unconfirmed links
  retain their own state, including when several programs share a broker.
- Local runtimes keep their names and appear once when they discover each other.
  Start prepares the toolchain on a new computer. The canvas labels the control
  path to each host separately from its program connections.
- Connection forms check the destination before saving, testing or applying.
  Selecting a different runtime cannot redirect a pending change to it.
