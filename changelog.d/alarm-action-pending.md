### Fixed

- The runtime display sends an alarm action once, however often the operator presses it while it is
  on its way. The alarm list's Acknowledge says Sending… and takes no press until the runtime has
  answered and the next alarm list shows the result; the same action in the alarm's dialog sends
  nothing meanwhile. A double press used to send a second acknowledgement, which the runtime refused
  and recorded as the operator's action (specification 39 §13.5 item 4).
