### Fixed

- On an ESP32-C6, every block of an upload takes the program region. An image under 32 KiB and the transfer's
  part buffer took the data heap, leaving the chip less working memory.
