### Fixed

- A forced variable located at an output address (`Speed AT %QW2 : INT`) now drives its output with the forced value.
  Before, the variable read its forced value but the output kept the value the program wrote in the scan, so the
  drivers got the program's value.
- A forced or written member of a `STRUCT OVERLAP` located at an input or an output (`whole AT %B0 : WORD`) now holds
  every byte of it, and a `BOOL` member that takes one bit of its byte only that bit. Before, an input held the first
  byte alone, so the program read the rest from the input.
