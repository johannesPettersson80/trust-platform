### Fixed

- An online change of a program in which a function block takes an open array as an in-out
  (`VAR_IN_OUT data : ARRAY[*] OF BYTE`), such as `Comm.TcpClient`'s buffers, was refused with
  "invalid project folder 'the program image's type table does not read'". The change now carries
  the block's values, and its next call binds the array again (specification 44 §5.8, §12.2).
