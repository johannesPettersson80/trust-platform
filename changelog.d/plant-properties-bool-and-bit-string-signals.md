### Fixed

- Plant Properties offers the `BOOL` and bit-string (`BYTE`, `WORD`, `DWORD`, `LWORD`) outputs, memory values and inputs
  of the program as a plant's command and feedback signals, as the runtime takes them. Before, it offered numeric signals
  alone and refused a plant bound to a `BOOL` output, such as a pump's on/off command, so that the plant could not be
  saved.
