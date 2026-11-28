import * as child from "child_process";

/**
 * The `DISPLAY` value for what Xvfb wrote to the file descriptor of `-displayfd` once it listens (specification 22,
 * "Acceptance journeys on the packaged extension"): `":<n>"` for a line with the display's number, undefined while the line
 * is not complete. Throws when the line holds anything but a number.
 */
export function displayFromXvfb(written: string): string | undefined {
  const newline = written.indexOf("\n");
  if (newline < 0) {
    return undefined;
  }
  const number = written.slice(0, newline).trim();
  if (!/^\d+$/.test(number)) {
    throw new Error(`Xvfb wrote "${number}" for its display`);
  }
  return `:${number}`;
}

/** The X server of one acceptance session, and how to stop it. */
export type SessionDisplay = { display: string; stop(): void };

/**
 * Starts an X server of its own for one acceptance session on Linux when Xvfb is installed, so that no session runs on a
 * display that an earlier one used: 1920×1080 at 24 bits, no TCP listener. Undefined elsewhere, where the session uses the
 * display the run was started under.
 */
export async function startSessionDisplay(timeoutMs = 10_000): Promise<SessionDisplay | undefined> {
  if (process.platform !== "linux") {
    return undefined;
  }
  const xvfb = child.spawnSync("sh", ["-c", "command -v Xvfb"], { encoding: "utf8" }).stdout.trim();
  if (!xvfb) {
    return undefined;
  }
  const server = child.spawn(xvfb, ["-displayfd", "3", "-screen", "0", "1920x1080x24", "-nolisten", "tcp"], {
    stdio: ["ignore", "ignore", "ignore", "pipe"],
  });
  const output = server.stdio[3] as NodeJS.ReadableStream | null;
  const display = await new Promise<string>((resolve, reject) => {
    let written = "";
    const fail = (error: Error) => {
      clearTimeout(timer);
      server.kill();
      reject(error);
    };
    const timer = setTimeout(() => fail(new Error(`Xvfb gave no display within ${timeoutMs} ms`)), timeoutMs);
    output?.on("data", (chunk: Buffer) => {
      written += chunk.toString();
      try {
        const value = displayFromXvfb(written);
        if (value) {
          clearTimeout(timer);
          resolve(value);
        }
      } catch (error) {
        fail(error as Error);
      }
    });
    server.on("exit", (code, signal) => fail(new Error(`Xvfb ended with ${signal ?? code} before it gave a display`)));
  });
  return { display, stop: () => void server.kill() };
}
