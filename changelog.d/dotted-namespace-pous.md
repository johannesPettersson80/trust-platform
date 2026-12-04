### Fixed

- A POU of a namespace declared by a qualified name, such as `NAMESPACE Lab.Timers.Fine`, or by a
  qualified name around a nested `NAMESPACE`, now has its full name in the running program, as IEC
  61131-3 Table 65 gives it and as the editor shows it. Before, the build named it without that
  namespace: a function block there could not be built ("function block Lab.Timers.Fine.Counter is
  not compiled yet"), and a global POU of the same name as one there made the build fail with
  "duplicate FUNCTION name".
