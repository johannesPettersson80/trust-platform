### Fixed

- A program calls its own `PRIVATE` and `PROTECTED` methods, from its body, its actions and its other methods.
  Every such call was refused with "cannot access PRIVATE member", and so was the method's assignment to its
  own result (specification 04 §4).
