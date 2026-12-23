"""Specification 22, "CI reliability and release-gate artifact contract": the portable lane runs Clippy with
warnings denied for each chip's target and the WebAssembly runtime's, on the no_std core and on each board
adapter (the C6's and the WebAssembly runtime's with the shared services), since the Linux Clippy job never
compiles the code that only those targets compile (G301; specification 44 §8.10). For the code of the program
interface that only a 32-bit computer compiles, the Clippy job itself runs Clippy for one (G916).
"""

import unittest
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parents[2]


class PortableLaneLintsTest(unittest.TestCase):
    def setUp(self):
        workflow = yaml.safe_load((ROOT / ".github/workflows/ci.yml").read_text())
        self.job = workflow["jobs"]["portable-core"]
        self.commands = [step.get("run", "") for step in self.job["steps"]]

    def test_each_chip_target_is_linted_with_warnings_denied(self):
        # Worked from the lane's matrix: two chip targets and the WebAssembly runtime's, each linted on the
        # no_std core and on its board adapter, the C6's and the WebAssembly runtime's with the services.
        # Catches a lane that goes back to `cargo check`, which let the C6 adapter's Clippy findings reach main
        # (G301), a lint whose warnings pass, and a target left out, such as the WebAssembly runtime's, whose
        # host interface no other job compiles.
        targets = {entry["target"]: entry["board_adapter"] for entry in self.job["strategy"]["matrix"]["include"]}
        self.assertEqual(
            targets,
            {
                "riscv32imac-unknown-none-elf": "trust-platform-esp32",
                "thumbv8m.main-none-eabihf": "trust-platform-stm32u5",
                "wasm32-unknown-unknown": "trust-platform-wasm",
            },
        )
        lints = [command for command in self.commands if command.startswith("cargo clippy")]
        self.assertEqual(len(lints), 3, lints)
        for command in lints:
            self.assertTrue(command.endswith("-- -D warnings"), command)
        self.assertIn("-p trust-runtime-core --no-default-features --target ${{ matrix.target }}", lints[0])
        self.assertIn(
            "-p ${{ matrix.board_adapter }} -p trust-runtime-services --target ${{ matrix.target }}", lints[1]
        )
        self.assertIn("-p trust-platform-stm32u5 --target thumbv8m.main-none-eabihf", lints[2])
        checks = [command for command in self.commands if command.startswith("cargo check")]
        self.assertEqual(checks, [], "a step that only checks lets Clippy findings through")

    def test_the_quick_tier_lints_the_program_interface_for_a_32_bit_computer(self):
        # The Clippy job runs for every pull request, the Linux ARMv7 job in the full tier alone. Catches the step
        # removed or without the tests (`--all-targets`), whose code for 32-bit computers turned main red on
        # 23 December 2026 (G916), and a toolchain without the target, which fails the job.
        job = yaml.safe_load((ROOT / ".github/workflows/ci.yml").read_text())["jobs"]["clippy"]
        self.assertNotIn("if", job, "the job runs in both tiers")
        commands = [step.get("run", "") for step in job["steps"]]
        self.assertIn(
            "cargo clippy --locked --target armv7-unknown-linux-gnueabihf -p trust-plc-abi --features host "
            "--all-targets -- -D warnings",
            commands,
        )
        toolchains = [step["with"] for step in job["steps"] if "rust-toolchain" in step.get("uses", "")]
        self.assertIn("armv7-unknown-linux-gnueabihf", toolchains[0]["targets"].split(","))


if __name__ == "__main__":
    unittest.main()
