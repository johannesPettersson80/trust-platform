### Fixed

- OSCAT: `CALENDAR_CALC` reported `NIGHT` on its first call at any hour, because it compared the local time with
  sunrise and sunset before working them out for the day; a program that started at noon saw night for its first
  scan, and the first call of every day used the day before's times. It now works out the day's sun times first,
  as upstream OSCAT's documentation of `NIGHT` describes. The OSCAT OOP library's `CalendarClock` follows.
- OSCAT: `FIFO_16`, `FIFO_32`, `STACK_16` and `STACK_32` now start empty, as upstream OSCAT declares them. A fresh
  block reported that it held data, so a read before the first write or reset faulted the program (a stack read
  element -1) or returned an element never written (a FIFO).
