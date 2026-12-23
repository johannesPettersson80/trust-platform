### Fixed

- The debug adapter and the language server no longer crash over a log line that nobody reads. When VS
  Code ended a debug session it closed the adapter's log, and a line that an OPC UA link wrote after
  that ended the whole adapter with a crash report. Such a line is dropped now.
- The runtime's supervision of a program that does not return no longer ends when standard error is
  closed, as after the program that started the runtime has ended. With `hang_action = "abort"` the
  process would then not have ended.
