import * as assert from "assert";
import * as child from "child_process";
import { displayFromXvfb, startSessionDisplay } from "../../acceptance/display";

// Specification 22, "Acceptance journeys on the packaged extension": on Linux with Xvfb installed, each session runs on an
// X server of its own (checklist W50: VS Code ended with SIGTRAP after the hmi-equipment journey on CI, where every session
// shared one X server, and never on the builder, where each had its own).
suite("Acceptance runner session displays (specification 22)", () => {
  test("Xvfb's display number becomes a DISPLAY value once its line is complete", () => {
    // Xvfb writes the number and a newline to the -displayfd descriptor. Catches a value taken from half a line, which
    // would point the session at another display, and a number without its colon.
    assert.strictEqual(displayFromXvfb("9"), undefined);
    assert.strictEqual(displayFromXvfb("99\n"), ":99");
    assert.strictEqual(displayFromXvfb(" 7 \n"), ":7");
  });

  test("anything but a number on the line is an error", () => {
    // Catches a message of Xvfb's taken for a display.
    assert.throws(() => displayFromXvfb("Fatal server error\n"), /Fatal server error/);
  });

  test("a session display is a running X server until it is stopped", async function () {
    // Where Xvfb is installed (the VS Code job's runner has it), the runner starts one and gets its display. Catches a
    // server started without the descriptor its display comes on, which would wait out the timeout.
    if (process.platform !== "linux" || !child.spawnSync("sh", ["-c", "command -v Xvfb"]).stdout.toString().trim()) {
      this.skip();
    }
    const session = await startSessionDisplay();
    assert.ok(session, "Xvfb is installed, so a display starts");
    assert.match(session.display, /^:\d+$/);
    session.stop();
  });
});
