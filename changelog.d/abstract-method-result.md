### Fixed

- Under the IEC rules an `ABSTRACT` method with a result (`METHOD PUBLIC ABSTRACT Area : REAL`) no
  longer gets E206 "missing return value", so an abstract class or function block with such a
  method builds. The method has no implementation: the classes and function blocks that derive from
  its owner implement it (IEC 61131-3 Ed.3 §6.6.5.8.3), and a call on an instance reaches the
  implementation of the instance's own class or block.
- An `ABSTRACT` method's inputs no longer warn as unused parameters (W002): the method has no body
  to read them, and the methods that implement it keep its signature.
