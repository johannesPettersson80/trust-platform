### Fixed

- A compiled statement reads its variables in the order in which it names them (IEC 61131-3
  §7.3.2). Before, `x + F(v := x)` took the value that the function `F` wrote to `x` through its
  `VAR_IN_OUT`, not the value that `x` had before the call: with `x = 2`, an `F` that writes 5 and
  gives 1 made the sum 6 instead of 3. Comparisons, bit operations, texts, the inputs of standard
  functions, and arrays and structures given as inputs before such a call were wrong in the same
  way. A program is affected when one statement names a variable and later calls a function, a
  method or a property that changes that variable.
- The variable that takes an output is chosen where the call names it: `Read(first => k,
  second => a[k])` writes `second` to the element that `k` names before the call. Before, it wrote
  to the element that the new `k` names.
