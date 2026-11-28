### Changed

- The OSCAT example `closed_loop_polymorphism` now controls: both of its projects run their PI or PID controller
  in automatic against a simulated pressure loop and hold it at 7 bar, where before they held the controller in
  manual at 42 % and never controlled. Tests in each project run the loop for 120 s of simulated time with each
  controller and check that it settles at 7 bar with the valve at 70 %, and the README walks through both
  projects step by step with the output of real runs. The two short READMEs of its projects are gone.
