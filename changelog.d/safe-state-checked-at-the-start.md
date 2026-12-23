### Fixed

- A chip and a computer check the safe state when they start the program, no longer only at an online change: a safe value that its output cannot take, or an output so far away that the device has no memory for it, refuses the start with the reason. Until now they found out at the fault, when the outputs should have become safe. The memory for the safe state is set aside at the start too.
