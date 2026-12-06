### Fixed

- The runtime's web server reads every connection of a burst. A browser opens up to six connections
  to a server at once; when they came faster than the server's idle threads woke, the last of them
  were never read while the first ones stayed open, so a page such as the Web IDE could wait forever
  for some of its files on a busy computer. The fix is upstream's, tiny-http/tiny-http#291, in
  truST's copy of tiny_http.
