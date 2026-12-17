### Added

- Discover finds the Linux computers that truST can be installed on over SSH, as the new source
  Computers (`trust-runtime discover --only computer`; specification 11, "Computers"). It lists a
  board on a USB cable that gives this computer a network, such as a BeagleBone Black, at the other
  end of that two-host network; every computer on the local network that announces SSH over mDNS;
  and, for the hosts and the subnet that you name, every SSH server that answers on port 22. Each
  result shows its name, its address, how it was found and the identification line of its SSH
  server, which the search only reads: it never signs in and sends nothing. A USB adapter on an
  office or plant network is not taken for a board, and nothing behind it is probed. The search
  runs Computers from This computer only: with a runtime as the origin, the choice is disabled
  and says so (specification 25 §2).
