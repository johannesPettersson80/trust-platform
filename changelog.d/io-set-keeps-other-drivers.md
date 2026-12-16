### Fixed

- A change of one field of an I/O module in the Web IDE's Hardware tab, or through `POST /api/ide/io/edit` and
  `POST /api/config-ui/io/edit`, leaves the other drivers of `io.toml` as they are written. It left out their empty
  optional values, such as a hand-written `vendor_name = ""`, as it leaves out those of the driver that it changes.
