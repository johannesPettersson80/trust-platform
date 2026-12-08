### Fixed

- Under the IEC rules an `ABSTRACT` method with a result no longer gets E206 "missing return value", so an
  abstract class or function block with such a method builds, and the method's inputs no longer warn as unused
  (W002).
