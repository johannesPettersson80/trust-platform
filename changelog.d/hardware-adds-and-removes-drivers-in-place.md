### Fixed

- Adding a module on the Web IDE's Hardware canvas, removing one and choosing a preset now change only
  their driver in `io.toml`: the comments, the other drivers, `enabled = false` and the safe state
  stay as they were written. Before, each saved the whole configuration rebuilt from the canvas's
  modules: one driver of each name, so a second Modbus/TCP coupler was merged away, with a `FALSE`
  safe value added for each output module, and removing the last module wrote the stored drivers
  back. A module that you add starts with the values that `trust-runtime comm schema` gives a new
  connection, as Devices & Connections shows one; the board's own GPIO, simulated or loopback driver
  is added once. Removing a module removes its driver, with every module of it, as the inspector's
  **Remove Driver** says where there are several; removing the last driver leaves the `loopback`
  driver, since `io.toml` needs one. The OPC UA module is refused with the reason: the runtime's
  OPC UA server is set in `runtime.toml`. The canvas now draws every driver, a second of one name
  too, and an EtherCAT bus's slices show the bus's values with their model and slot instead of the
  palette's defaults. `POST /api/ide/io/edit` and `POST /api/config-ui/io/edit` take the new `add`,
  `remove` and `replace` edits (specification 11, I/O configuration routes).
