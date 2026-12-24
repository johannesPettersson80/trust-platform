### Fixed

- A scan that ends because the retained values could not be saved, for example on a full disk, sends nothing
  to the S7, EtherNet/IP, ADS and OPC UA devices. Its outputs went to them although the scan failed and the
  drivers never got them (specification 10 §4.7).
