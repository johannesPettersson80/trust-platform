### Fixed

- `PT` and `ET` of a `TON_LTIME`, `TOF_LTIME` or `TP_LTIME` are `LTIME`s in Live Values, the debugger and the HMI,
  and take one when they are written. They were shown as `TIME`s, and an `LTIME` was refused. The values that an
  earlier release saved for a retained long timer are restored.
