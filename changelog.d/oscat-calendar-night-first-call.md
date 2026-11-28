### Fixed

- OSCAT: `CALENDAR_CALC` reported `NIGHT` on its first call at any hour, because it compared the local time with
  sunrise and sunset before working them out for the day; a program that started at noon saw night for its first
  scan, and the first call of every day used the day before's times. It now works out the day's sun times first,
  as upstream OSCAT's documentation of `NIGHT` describes. The OSCAT OOP library's `CalendarClock` follows.
