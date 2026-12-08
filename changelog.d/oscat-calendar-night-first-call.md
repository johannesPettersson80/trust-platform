### Fixed

- OSCAT: `CALENDAR_CALC`, and with it `CalendarClock`, works out the day's sun times before `NIGHT`, which was
  TRUE at its first call at any hour.
- OSCAT: `FIFO_16`, `FIFO_32`, `STACK_16` and `STACK_32` start empty, as upstream declares them; a read before
  the first write faulted or returned an element never written.
