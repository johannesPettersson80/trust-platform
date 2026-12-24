### Fixed

- **First EtherCAT exchange.** A failed first read or write now follows `on_error` just like
  later exchanges, while a layout that differs from the configuration still faults the driver.
