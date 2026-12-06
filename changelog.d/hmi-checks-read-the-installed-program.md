### Fixed

- While the program is stopped, an HMI deployment, a program deployment and `program.install` (`trust-runtime ctl install`) check the HMI's bindings against the installed program, which the next start runs, and no longer against the program that stopped. Before, an HMI deployed between an installation and the start could be refused although it fit the installed program, or taken although it did not, and a second installation was compared with the wrong program.
