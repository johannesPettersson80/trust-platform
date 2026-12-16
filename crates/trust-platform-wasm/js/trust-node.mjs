#!/usr/bin/env node
// A device of the truST WebAssembly runtime on this computer, hosted by Node.js 20 or later (specification 44
// NX-21). The instance runs in a worker thread whose waits block, so that it debugs; its storage is a folder of
// files that outlives the process; its control link is served to the clients below. A reset, a trap or a starved
// watchdog ends the instance and boots a new one on the same storage, as a chip restarts, and the requests it had
// not taken go to the new one.
//
//   node trust-node.mjs <trust_platform_wasm.wasm> --storage <folder> [--stdio] [--listen <endpoint>]...
//                       [--id <16 hexadecimal digits>] [--program-bytes <n>] [--checkpoint-bytes <n>]
//
// --stdio            the process's standard input and output are the link of a local client, as a chip's cable is:
//                    only the program that starts the device talks on it.
// --listen tcp://<address>:<port>
//                    network clients, which the access rules treat as trust-runtime's TCP clients: without the
//                    device's control token they are Viewers. Port 0 takes a free port.
// --listen unix://<path>
//                    local clients on a socket that only this user may open, as trust-runtime's local socket
//                    (Linux and macOS).
// --id               the device's identity; by default the one kept in the storage folder, made at its first start.
//
// Every log line goes to the standard error; a listener's first line names its address: `listening on <endpoint>`.

import {
  closeSync,
  existsSync,
  fdatasyncSync,
  fstatSync,
  lstatSync,
  openSync,
  readFileSync,
  readSync,
  unlinkSync,
  writeFileSync,
  writeSync,
  mkdirSync,
  realpathSync,
} from "node:fs";
import { createServer, isIPv4 } from "node:net";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { isMainThread, parentPort, Worker, workerData } from "node:worker_threads";

import { LOCAL_CLIENT, SharedLink, TrustInstance } from "./trust-host.mjs";

const SECTOR_BYTES = 4096;

/** The longest line a client may send without its end before the device closes its connection. */
const LINE_LIMIT = 1 << 20;

/** The boot causes of NX-19 by the way an instance ended. */
const CAUSES = { power_on: 0, panic: 1, watchdog: 2, requested: 3 };

/** The files of the eight areas of NX-19, in area order. */
const AREAS = [
  "program-0",
  "program-1",
  "checkpoint-0",
  "checkpoint-1",
  "settings-0",
  "settings-1",
  "pairings-0",
  "pairings-1",
];

/**
 * The eight areas of NX-19 as files of a folder, with a flash's rules: a new file reads erased (0xff), a write
 * clears bits in whole 4-byte units, and each write reaches the disk before the call returns, so that the instance's
 * own order of writes survives a power loss. The process opens the files once; each instance's worker uses them
 * through their descriptors, which outlive the worker.
 */
export class FileStorage {
  /** Opens the areas in `folder`, creating them erased; a folder made with other sizes is refused. */
  static open(folder, programBytes, checkpointBytes) {
    mkdirSync(folder, { recursive: true });
    const sectors = [SECTOR_BYTES, SECTOR_BYTES, SECTOR_BYTES, SECTOR_BYTES];
    const sizes = [programBytes, programBytes, checkpointBytes, checkpointBytes, ...sectors];
    const files = AREAS.map((name, area) => {
      const path = join(folder, `${name}.bin`);
      if (!existsSync(path)) {
        writeFileSync(path, new Uint8Array(sizes[area]).fill(0xff));
      }
      const file = openSync(path, "r+");
      const bytes = fstatSync(file).size;
      if (bytes !== sizes[area]) {
        closeSync(file);
        throw new Error(`${path} holds ${bytes} bytes; the device's areas of this kind hold ${sizes[area]}`);
      }
      return file;
    });
    return new FileStorage({ files, sizes, programBytes, checkpointBytes });
  }

  constructor({ files, sizes, programBytes, checkpointBytes }) {
    this.handles = { files, sizes, programBytes, checkpointBytes };
    this.files = files;
    this.sizes = sizes;
    this.programBytes = programBytes;
    this.checkpointBytes = checkpointBytes;
  }

  fits(area, offset, length) {
    return area < this.files.length && offset + length <= this.sizes[area];
  }

  read(area, offset, into) {
    if (!this.fits(area, offset, into.length)) {
      return 1;
    }
    readSync(this.files[area], into, 0, into.length, offset);
    return 0;
  }

  program(area, offset, bytes) {
    if (offset % 4 !== 0 || bytes.length % 4 !== 0 || !this.fits(area, offset, bytes.length)) {
      return 1;
    }
    const cells = new Uint8Array(bytes.length);
    readSync(this.files[area], cells, 0, cells.length, offset);
    for (let at = 0; at < bytes.length; at += 1) {
      cells[at] &= bytes[at];
    }
    return this.write(area, cells, offset);
  }

  erase(area, offset, length) {
    if (offset % SECTOR_BYTES !== 0 || length % SECTOR_BYTES !== 0 || !this.fits(area, offset, length)) {
      return 1;
    }
    return this.write(area, new Uint8Array(length).fill(0xff), offset);
  }

  write(area, bytes, offset) {
    writeSync(this.files[area], bytes, 0, bytes.length, offset);
    fdatasyncSync(this.files[area]);
    return 0;
  }

  close() {
    this.files.forEach((file) => closeSync(file));
  }
}

/** The 19 bytes of a network client at `address`, `port` (NX-19, `receive`): 4 or 6, the address, the port. */
export function networkPeer(address, port) {
  const peer = new Uint8Array(19);
  const mapped = address.toLowerCase().startsWith("::ffff:") ? address.slice(7) : address;
  if (isIPv4(mapped)) {
    peer[0] = 4;
    peer.set(ipv4Bytes(mapped), 1);
  } else {
    peer[0] = 6;
    peer.set(ipv6Bytes(address), 1);
  }
  peer[17] = port >> 8;
  peer[18] = port & 0xff;
  return peer;
}

function ipv4Bytes(text) {
  return text.split(".").map(Number);
}

function ipv6Bytes(text) {
  const [head, tail] = text.split("%")[0].split("::");
  const words = (part) =>
    part
      ? part.split(":").flatMap((word) => {
          if (!word.includes(".")) {
            return [parseInt(word, 16)];
          }
          const [a, b, c, d] = ipv4Bytes(word);
          return [(a << 8) | b, (c << 8) | d];
        })
      : [];
  const front = words(head);
  const back = tail === undefined ? [] : words(tail);
  const all = front.concat(new Array(8 - front.length - back.length).fill(0), back);
  return all.flatMap((word) => [word >> 8, word & 0xff]);
}

/** The device's arguments, or a usage error. */
function parseArguments(argv) {
  const options = { listen: [], stdio: false, programBytes: 16 << 20, checkpointBytes: 1 << 20 };
  const rest = [...argv];
  options.module = rest.shift();
  while (rest.length > 0) {
    const name = rest.shift();
    if (name === "--stdio") {
      options.stdio = true;
      continue;
    }
    const value = rest.shift();
    if (value === undefined) {
      throw new Error(`${name} needs a value`);
    }
    if (name === "--storage") {
      options.storage = value;
    } else if (name === "--listen") {
      options.listen.push(value);
    } else if (name === "--id") {
      options.id = value;
    } else if (name === "--program-bytes" || name === "--checkpoint-bytes") {
      const bytes = Number(value);
      if (!Number.isInteger(bytes) || bytes <= 0 || bytes % SECTOR_BYTES !== 0) {
        throw new Error(`${name} must be a positive multiple of ${SECTOR_BYTES}`);
      }
      options[name === "--program-bytes" ? "programBytes" : "checkpointBytes"] = bytes;
    } else {
      throw new Error(`unknown argument ${name}`);
    }
  }
  if (!options.module || options.module.startsWith("--") || !options.storage) {
    throw new Error(
      "usage: node trust-node.mjs <trust_platform_wasm.wasm> --storage <folder> [--stdio] [--listen <endpoint>]...",
    );
  }
  if (!options.stdio && options.listen.length === 0) {
    throw new Error("give --stdio or at least one --listen: the device has no client otherwise");
  }
  return options;
}

/** The device's identity: `--id`, else the one in the storage folder, made at random at its first start. */
function identity(options) {
  const path = join(options.storage, "identity");
  let text = options.id;
  if (text === undefined && existsSync(path)) {
    text = readFileSync(path, "utf8").trim();
  }
  if (text === undefined) {
    text = Array.from(crypto.getRandomValues(new Uint8Array(8)), (byte) => byte.toString(16).padStart(2, "0")).join("");
    writeFileSync(path, `${text}\n`);
  }
  if (!/^[0-9a-f]{16}$/i.test(text)) {
    throw new Error(`the device's identity must be 16 hexadecimal digits, not ${text}`);
  }
  return BigInt(`0x${text}`);
}

function log(text) {
  process.stderr.write(`trust-node: ${text}\n`);
}

/** The words that a worker shares with the process: the watchdog's interval, the feeds, and whether it booted. */
const INTERVAL = 0;
const FEEDS = 1;
const BOOTED = 2;

/** The worker: one instance, booted on the process's storage, until it asks to be reset. */
async function runInstance({ module, storage, id, boot, cause, link, watch }) {
  const shared = new Int32Array(watch);
  const instance = await TrustInstance.create(module, {
    storage: new FileStorage(storage),
    link: new SharedLink(link),
    onReply: (text, connection) => parentPort.postMessage({ reply: text, connection }),
    onDiagnostic: (text) => parentPort.postMessage({ diagnostic: text }),
    onWatchdog: (ms) => Atomics.store(shared, INTERVAL, ms),
    onFeed: () => Atomics.add(shared, FEEDS, 1),
  });
  instance.boot({ id, boot, cause });
  Atomics.store(shared, BOOTED, 1);
  parentPort.postMessage({ ended: instance.runBlocking() });
  // The process ends the worker once it has read why the instance ended.
  Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0);
}

/** Calls `onLine` with each line that `stream` carries, without its end; a line beyond the limit ends the stream. */
function readLines(stream, onLine, onEnd) {
  let pending = "";
  stream.setEncoding("utf8");
  stream.on("data", (chunk) => {
    pending += chunk;
    for (let end = pending.indexOf("\n"); end >= 0; end = pending.indexOf("\n")) {
      onLine(pending.slice(0, end).replace(/\r$/, ""));
      pending = pending.slice(end + 1);
    }
    if (pending.length > LINE_LIMIT) {
      log(`a client sent a line longer than ${LINE_LIMIT} characters; its connection is closed`);
      pending = "";
      stream.destroy();
    }
  });
  stream.on("end", onEnd);
  stream.on("close", onEnd);
}

/** The process: the clients, the instance's worker, its watchdog and its reboots. */
async function main(argv) {
  const options = parseArguments(argv);
  const storage = FileStorage.open(options.storage, options.programBytes, options.checkpointBytes);
  const id = identity(options);
  const module = await WebAssembly.compile(readFileSync(options.module));
  /** The writer of each connection's replies; connection 0 is the standard output. */
  const writers = new Map();
  let connections = 0;
  let link = SharedLink.create();
  let device;
  let boots = 0;

  const start = (cause) => {
    boots += 1;
    const watch = new Int32Array(new SharedArrayBuffer(12));
    const worker = new Worker(new URL(import.meta.url), {
      workerData: { module, storage: storage.handles, id, boot: boots, cause, link: link.buffer, watch: watch.buffer },
    });
    const current = { worker, link, watch, feeds: 0, fedAt: performance.now(), over: false };
    device = current;
    worker.on("message", (message) => {
      if ("reply" in message) {
        writers.get(message.connection)?.(`${message.reply}\n`);
        current.link.flush();
      } else if ("diagnostic" in message) {
        log(`instance: ${message.diagnostic}`);
      } else if ("ended" in message) {
        void reboot(current, message.ended);
      }
    });
    const failed = (error) => {
      if (Atomics.load(watch, BOOTED) === 1) {
        void reboot(current, "panic", error);
      } else if (!current.over) {
        // An instance that cannot boot would fail the same way at every boot.
        log(`the instance did not boot: ${error.message}`);
        process.exit(1);
      }
    };
    worker.on("error", failed);
    worker.on("exit", (code) => failed(new Error(`its worker exited with ${code}`)));
  };

  const reboot = async (current, why, error) => {
    if (current.over) {
      return;
    }
    current.over = true;
    await current.worker.terminate();
    log(`the instance ended (${why}${error ? `: ${error.message}` : ""}); booting a new one`);
    const next = SharedLink.create();
    next.adopt(current.link.drain());
    link = next;
    start(CAUSES[why]);
  };

  const servers = [];
  const serve = (stream, peer) => {
    connections += 1;
    const connection = connections;
    writers.set(connection, (text) => stream.write(text));
    stream.on("error", () => stream.destroy());
    readLines(stream, (line) => link.push(line, peer, connection), () => writers.delete(connection));
  };
  for (const endpoint of options.listen) {
    servers.push(await listen(endpoint, serve));
  }
  start(CAUSES.power_on);

  // The host's watchdog (NX-19): an interval without a feed ends the instance.
  const watchdog = setInterval(() => {
    const current = device;
    const feeds = Atomics.load(current.watch, FEEDS);
    const interval = Atomics.load(current.watch, INTERVAL);
    if (feeds !== current.feeds) {
      current.feeds = feeds;
      current.fedAt = performance.now();
    } else if (interval > 0 && performance.now() - current.fedAt > interval) {
      void reboot(current, "watchdog");
    }
  }, 100);

  let ending = false;
  const shutdown = async () => {
    if (ending) {
      return;
    }
    ending = true;
    clearInterval(watchdog);
    device.over = true;
    await device.worker.terminate();
    servers.forEach((server) => server.close());
    storage.close();
    process.exit(0);
  };
  if (options.stdio) {
    writers.set(0, (text) => process.stdout.write(text));
    // The end of the standard input is the cable unplugged: the device ends with the program that started it.
    readLines(process.stdin, (line) => link.push(line, LOCAL_CLIENT, 0), () => void shutdown());
  }
  process.on("SIGINT", () => void shutdown());
  process.on("SIGTERM", () => void shutdown());
}

/** Serves `endpoint`, each connection through `serve(stream, peer)`. */
function listen(endpoint, serve) {
  const unix = endpoint.startsWith("unix://");
  if (!unix && !endpoint.startsWith("tcp://")) {
    throw new Error(`the endpoint ${endpoint} is neither tcp://<address>:<port> nor unix://<path>`);
  }
  if (unix && process.platform === "win32") {
    throw new Error("unix:// endpoints exist on Linux and macOS; on Windows use --stdio or tcp://");
  }
  const server = createServer((socket) => {
    serve(socket, unix ? LOCAL_CLIENT : networkPeer(socket.remoteAddress ?? "0.0.0.0", socket.remotePort ?? 0));
  });
  return new Promise((resolve, reject) => {
    server.once("error", reject);
    const ready = () => {
      const address = server.address();
      const shown = unix
        ? endpoint
        : `tcp://${address.family === "IPv6" ? `[${address.address}]` : address.address}:${address.port}`;
      log(`listening on ${shown}`);
      resolve(server);
    };
    if (unix) {
      const path = endpoint.slice("unix://".length);
      // A socket that a device before this one left; any other file stays.
      if (existsSync(path) && lstatSync(path).isSocket()) {
        unlinkSync(path);
      }
      // Only this user may open the socket, from its creation on.
      const mask = process.umask(0o177);
      server.listen(path, () => {
        process.umask(mask);
        ready();
      });
    } else {
      const { hostname, port } = new URL(`http://${endpoint.slice("tcp://".length)}`);
      server.listen(Number(port || 0), hostname.replace(/^\[|\]$/g, ""), ready);
    }
  });
}

/** Whether Node.js runs this file as its program, by the real paths of both: a path through a link runs it too. */
function runAsProgram() {
  try {
    return Boolean(process.argv[1]) && realpathSync(process.argv[1]) === realpathSync(fileURLToPath(import.meta.url));
  } catch {
    return false;
  }
}

if (!isMainThread) {
  await runInstance(workerData);
} else if (runAsProgram()) {
  try {
    await main(process.argv.slice(2));
  } catch (error) {
    log(error.message);
    process.exit(2);
  }
}
