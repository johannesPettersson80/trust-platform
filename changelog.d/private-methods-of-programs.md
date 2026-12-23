### Fixed

- A program calls its own `PRIVATE` and `PROTECTED` methods, from its body, its actions and its other methods.
  Every such call was refused with "cannot access PRIVATE member", and so was the method's assignment to its
  own result (specification 04 §4). Another program, which a CODESYS `vendor_profile` lets call `Main.Method()`,
  is refused a `PRIVATE` or a `PROTECTED` one; it was let through.
