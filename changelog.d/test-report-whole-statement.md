### Fixed

- A failed test whose assertion spans several lines reports the whole statement in every output format (human,
  TAP, JUnit, JSON), not only its first line, such as `ASSERT_EQUAL(`.
