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
- The outputs of a function block or a program are copied in the order in which it declares them,
  as those of a function are. This matters when a call gives two outputs to one variable, such as
  `a[0]` and `a[i]` with `i = 0`: the variable keeps the output that is declared last.
- All outputs of a call are taken before the first of their variables is written. Before, an output
  whose value did not fit its variable, such as 7 for a range of 0 to 5, stopped the program after
  other outputs had been written, and an output written to a variable that is itself an output of
  the called program changed that one before it was copied.
- An input of a function block or a program keeps the value that the call gives it. Before, a later
  input whose function wrote to that input of the instance changed it.
- An output connected to a property is refused by the build, which says what to write instead.
  Before, the output's value was lost: the property's `SET` never ran.
- A structure or an array that holds a function block's instance can be given to a function or a
  method as an input, and a function that returns such a structure can be called wherever the
  structure goes. Before, the build ended with an error.
