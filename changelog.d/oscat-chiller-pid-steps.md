### Changed

- The OSCAT example `chiller_temperature_pid` now controls: both of its projects run their PID controller in
  automatic against a simulated chilled-water loop and hold the water at 7 °C, where before they held the
  controller in manual at 45 % and never controlled. The gain is negative, as a cooling loop needs with OSCAT's
  controller; the positive gain they had would have closed the valve as the water warmed. A test in each project
  runs the loop for 120 s of simulated time and checks that it settles at 7 °C with the valve at 70 %, and the
  README walks through both projects step by step with the output of real runs. The two short READMEs of its
  projects are gone.
