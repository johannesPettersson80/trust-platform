### Fixed

- A program image whose array type has bounds out of order, or more than `i64::MAX` apart, is refused
  when it is admitted (`image TYPES record <n>: array bounds out of order or too wide`), instead of
  when an element of that array is read.
