### Fixed
- A runtime refuses a program built for another CPU, another kernel interface or another program
  library for that reason, with the message that says to rebuild the project, also when the program
  holds a section that this runtime does not know, as a later release's program can. It answered
  "image has unknown section" instead (specification 44 §10.2).
