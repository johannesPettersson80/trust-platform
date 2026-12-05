### Fixed

- **HMI Builder: the live problems and the variable picker follow the runtime's binding rules**
  (specification 39 §7). A property is listed and accepted where its GET only returns a variable,
  and written where its SET only assigns that variable, as `trust-runtime hmi check` and
  deployment decide. A write binding is refused where the runtime refuses it, with its reason:
  `is an output of Pump`, `is a constant` or `is a property the HMI can only read`. Before, the
  editor refused a write to every property and to a function block's public variable as
  read-only, and accepted a read binding to a property whose GET computes, which the running HMI
  then showed as not in the running program.
