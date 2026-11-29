### Fixed

- OSCAT's `DEG_TO_DIR` faulted the program for a negative angle, such as a heading of -100 degrees, which indexed its
  names below 0, and for a large angle, which overflowed its arithmetic. It now takes any angle as its remainder of 360,
  so -100 degrees is W and 450 degrees is E.
