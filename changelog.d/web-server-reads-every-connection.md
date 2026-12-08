### Fixed

- The runtime's web server reads every connection of a burst; on a busy computer the last of a browser's six
  connections could go unread, so a page such as the Web IDE waited forever. The fix is upstream's,
  tiny-http/tiny-http#291, in truST's copy of tiny_http.
