### Fixed

- A failed `ASSERT_*` test, and every other message that shows a value, printed a date or a time of day as its raw
  ticks, such as `expected TOD#0, actual TOD#13078374`. Dates and times now read as IEC 61131-3 literals:
  `D#2026-07-01`, `TOD#03:37:58.374`, `DT#2026-07-01-19:31:00.000`, and the long types with nine digits of the
  second, as `LTOD#03:37:58.374000001`. A time of day past a day or below midnight, which the arithmetic allows,
  keeps its hours or its minus sign, as `TOD#25:00:00.000`.
