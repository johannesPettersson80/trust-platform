// The host of the truST WebAssembly runtime for JavaScript engines (specification 44 NX-17 to NX-21): a browser's
// dedicated worker, Node.js, Deno or Bun. One `TrustInstance` is one device. It gives the runtime's instance a clock,
// durable storage, the process image and the control link through the host interface, version 1, and binds each
// program's module into the instance's memory and function table. Every rule of a device is the instance's own;
// a host carries bytes and keeps time.

/** The version of the host interface that this host implements (NX-19, NX-20). */
export const INTERFACE_VERSION = 1;

/** The longest request the instance takes: a chip's frame (NX-19; specification 34 PORT-05). */
export const FRAME_BYTES = 8192;

/** The peer of a local client: tag 0 and no address (NX-19, `receive`). */
export const LOCAL_CLIENT = new Uint8Array(19);

/** The bytes of a device settings or pairing sector (NX-19). */
const SECTOR_BYTES = 4096;

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/**
 * The eight storage areas of NX-19 held in memory: two program slots, two checkpoint slots, and two sectors each of
 * the device settings and of the pairings. A new area reads 0xff in every byte, and each keeps what is written as it
 * is: the instance programs and erases the areas as a flash does. Any object with these two methods and the two
 * sizes is storage too, such as files (`trust-node.mjs`) or a browser's IndexedDB behind a write-through copy.
 */
export class MemoryStorage {
  constructor(programBytes, checkpointBytes) {
    this.programBytes = programBytes;
    this.checkpointBytes = checkpointBytes;
    this.areas = [programBytes, programBytes, checkpointBytes, checkpointBytes]
      .concat([SECTOR_BYTES, SECTOR_BYTES, SECTOR_BYTES, SECTOR_BYTES])
      .map((bytes) => new Uint8Array(bytes).fill(0xff));
  }

  /** Fills `into` from `offset` of `area`: 0, or 1 outside the area. */
  read(area, offset, into) {
    const bytes = this.span(area, offset, into.length);
    if (!bytes) {
      return 1;
    }
    into.set(bytes);
    return 0;
  }

  /** Keeps `bytes` at `offset` of `area` as they are: 0, or 1 outside the area. */
  write(area, offset, bytes) {
    const target = this.span(area, offset, bytes.length);
    if (!target) {
      return 1;
    }
    target.set(bytes);
    return 0;
  }

  span(area, offset, length) {
    const bytes = this.areas[area];
    return bytes && offset + length <= bytes.length ? bytes.subarray(offset, offset + length) : undefined;
  }
}

/**
 * The control link within one thread: `push` queues a request, which the instance takes at its next pass. Its
 * waits do not block, so the host polls again at the deadline or at the next request, and such a host offers no
 * debugging (NX-20). A request is `{ bytes, length, peer, connection }`: `peer` the 19 bytes that the access rules
 * read, `connection` the host's own number for the client that `onReply` answers.
 */
export class QueueLink {
  constructor() {
    this.requests = [];
    this.wakes = 0;
    /** Called at each request, so that a driver polls at once. */
    this.onWake = () => {};
  }

  /** Queues one request, a JSON line without its end, from `peer` on `connection`. */
  push(line, peer = LOCAL_CLIENT, connection = 0) {
    const bytes = encoder.encode(line);
    // `receive` answers 0 when no request waits, so an empty line is no request.
    if (bytes.length > 0) {
      this.requests.push({ bytes, length: bytes.length, peer, connection });
      this.wakes = (this.wakes + 1) >>> 0;
      this.onWake();
    }
  }

  wakeCount() {
    return this.wakes;
  }

  pending() {
    return this.requests.length > 0;
  }

  next() {
    return this.requests.shift();
  }
}

/** The 32-bit words at the start of a `SharedLink`: its wake count, then the positions read and written. */
const WAKES = 0;
const READ = 1;
const WRITTEN = 2;
const HEADER_BYTES = 16;
/** A request's record in the ring: its length, its peer and its connection, then its bytes. */
const RECORD_HEAD = 4 + 19 + 4;

/**
 * The control link between two threads (NX-20). The thread that receives requests, a server's or a page's, pushes
 * each into a ring in a `SharedArrayBuffer` and wakes the instance's thread, a worker, whose waits block in
 * `Atomics.wait` until their deadline or the next request. So a request reaches the instance while `trust_poll`
 * waits, as the request that ends a debugger's hold must. One thread pushes, the other takes.
 */
export class SharedLink {
  /** A link whose ring holds `bytes` of requests, a power of two. */
  static create(bytes = 1 << 20) {
    return new SharedLink(new SharedArrayBuffer(HEADER_BYTES + bytes));
  }

  /** The link over `buffer`, the `buffer` of a link that `create` made, in either thread. */
  constructor(buffer) {
    this.buffer = buffer;
    this.header = new Int32Array(buffer, 0, HEADER_BYTES / 4);
    this.ring = new Uint8Array(buffer, HEADER_BYTES);
    this.mask = this.ring.length - 1;
    /** The requests that wait for room in the ring, in the pushing thread. */
    this.waiting = [];
  }

  /** Queues one request, a JSON line without its end, from `peer` on `connection`. */
  push(line, peer = LOCAL_CLIENT, connection = 0) {
    const bytes = encoder.encode(line);
    if (bytes.length > 0) {
      this.waiting.push({ bytes, length: bytes.length, peer, connection });
      this.flush();
    }
  }

  /** Moves the waiting requests into the ring while it has room; the pushing thread calls it after each reply. */
  flush() {
    while (this.waiting.length > 0) {
      const request = this.waiting[0];
      // A request longer than a frame goes by its length alone: the instance refuses it (NX-19, `receive`).
      const body = request.length <= FRAME_BYTES ? request.bytes : new Uint8Array(0);
      const read = Atomics.load(this.header, READ) >>> 0;
      const written = Atomics.load(this.header, WRITTEN) >>> 0;
      if (this.ring.length - ((written - read) >>> 0) < RECORD_HEAD + body.length) {
        return;
      }
      const head = new Uint8Array(RECORD_HEAD);
      const words = new DataView(head.buffer);
      words.setUint32(0, request.length, true);
      head.set(request.peer, 4);
      words.setUint32(23, request.connection, true);
      const end = this.copyIn(this.copyIn(written, head), body);
      Atomics.store(this.header, WRITTEN, end | 0);
      this.waiting.shift();
      Atomics.add(this.header, WAKES, 1);
      Atomics.notify(this.header, WAKES);
    }
  }

  wakeCount() {
    return Atomics.load(this.header, WAKES) >>> 0;
  }

  pending() {
    return Atomics.load(this.header, READ) !== Atomics.load(this.header, WRITTEN);
  }

  /** The next request in the ring, or undefined: the instance's thread, or the other once that thread ended. */
  next() {
    const read = Atomics.load(this.header, READ) >>> 0;
    if (read === Atomics.load(this.header, WRITTEN) >>> 0) {
      return undefined;
    }
    const head = this.copyOut(read, RECORD_HEAD);
    const words = new DataView(head.buffer);
    const length = words.getUint32(0, true);
    const stored = length <= FRAME_BYTES ? length : 0;
    const bytes = this.copyOut((read + RECORD_HEAD) >>> 0, stored);
    Atomics.store(this.header, READ, (read + RECORD_HEAD + stored) | 0);
    return { bytes, length, peer: head.slice(4, 23), connection: words.getUint32(23, true) };
  }

  /** Every request not yet taken, oldest first, for the link of the instance booted after this one ended. */
  drain() {
    const requests = [];
    for (let request = this.next(); request; request = this.next()) {
      requests.push(request);
    }
    return requests.concat(this.waiting.splice(0));
  }

  /** Takes over `requests` that another link held, oldest first. */
  adopt(requests) {
    this.waiting.push(...requests);
    this.flush();
  }

  /** Waits at most `ms` while the wake count is `observed`: the instance's thread, never a page's main thread. */
  block(ms, observed) {
    Atomics.wait(this.header, WAKES, observed | 0, ms);
  }

  copyIn(at, bytes) {
    for (let index = 0; index < bytes.length; index += 1) {
      this.ring[(at + index) & this.mask] = bytes[index];
    }
    return (at + bytes.length) >>> 0;
  }

  copyOut(at, length) {
    const bytes = new Uint8Array(length);
    for (let index = 0; index < length; index += 1) {
      bytes[index] = this.ring[(at + index) & this.mask];
    }
    return bytes;
  }
}

/** The engine's clocks: `performance.now()` from the instance's start, and `Date.now()`. */
export function engineClock() {
  const origin = performance.now();
  return {
    monotonicNs: () => BigInt(Math.round((performance.now() - origin) * 1e6)),
    utcMs: () => BigInt(Date.now()),
  };
}

/**
 * A clock that only its owner moves (`now`, in nanoseconds), for a co-simulation and for runs that repeat exactly:
 * `TrustInstance.runFor` moves it from deadline to deadline (NX-19, `monotonic_ns`). Its wall clock is the engine's
 * unless `utcMs` is replaced; one that answers a negative value has none, and the instance then refuses a program
 * that reads the date.
 */
export function steppedClock() {
  return {
    now: 0n,
    monotonicNs() {
      return this.now;
    },
    utcMs: () => BigInt(Date.now()),
  };
}

/** Refuses the `exports` of an instance whose interface version this host does not implement (NX-20). */
export function checkInterface(exports) {
  if (typeof exports.trust_interface_version !== "function") {
    throw new Error("the module is no truST runtime: it exports no trust_interface_version");
  }
  const version = exports.trust_interface_version() >>> 0;
  if (version !== INTERFACE_VERSION) {
    throw new Error(
      `the instance implements host interface version ${version}; this host implements ${INTERFACE_VERSION}`
    );
  }
}

/** One instance of the runtime: one device, with its own memory, storage and link. */
export class TrustInstance {
  /**
   * Instantiates the runtime's `module` (its bytes or a compiled `WebAssembly.Module`) and checks its interface
   * version; `boot` starts it. `options`: `storage` (a `MemoryStorage` or the like), `clock` (`engineClock()` by
   * default), `link` (a `QueueLink` by default), and the callbacks `onReply(text, connection)`,
   * `onOutputs(bytes, safe)`, `onDiagnostic(text)`, `onWatchdog(ms)` and `onFeed()`.
   */
  static async create(module, options) {
    const compiled = module instanceof WebAssembly.Module ? module : await WebAssembly.compile(module);
    const host = new TrustInstance(options);
    const instance = await WebAssembly.instantiate(compiled, { trust: host.imports() });
    checkInterface(instance.exports);
    host.exports = instance.exports;
    return host;
  }

  constructor({ storage, clock = engineClock(), link = new QueueLink(), ...callbacks }) {
    this.storage = storage;
    this.clock = clock;
    this.link = link;
    this.onReply = callbacks.onReply ?? (() => {});
    this.onOutputs = callbacks.onOutputs ?? (() => {});
    this.onDiagnostic = callbacks.onDiagnostic ?? (() => {});
    this.onWatchdog = callbacks.onWatchdog ?? (() => {});
    this.onFeed = callbacks.onFeed ?? (() => {});
    /** The input image that the next scan reads; missing bytes read 0. */
    this.inputs = new Uint8Array(0);
    /** The last output image, `{ bytes, safe }`. */
    this.outputs = undefined;
    this.connection = 0;
    this.deadlineNs = undefined;
    this.watchdogMs = 0;
    this.fedNs = 0n;
    this.resetAsked = false;
    this.lastDiagnostic = undefined;
    this.bound = new Map();
    /** The table's released slots, `[start, end)` ranges in order, none touching another (NX-19). */
    this.free = [];
  }

  /** Boots the instance, once: its identity `id` (64 bits), the host's `boot` count and the `cause` of NX-19. */
  boot({ id, boot = 1, cause = 0 }) {
    const { programBytes, checkpointBytes } = this.storage;
    const identity = BigInt.asUintN(64, BigInt(id));
    if (this.exports.trust_boot(identity, boot, cause, programBytes, checkpointBytes) < 0) {
      throw new Error(`trust_boot failed: ${this.lastDiagnostic}`);
    }
  }

  /** Runs the program on simulation time at `speed`, 1 to 100 (NX-19, `trust_simulation`). */
  simulation(speed) {
    if (this.exports.trust_simulation(speed) < 0) {
      throw new Error(`trust_simulation failed: ${this.lastDiagnostic}`);
    }
  }

  /** One pass of the resource loop; a port's failure throws, and so does a trap. */
  poll() {
    if (this.exports.trust_poll() < 0) {
      throw new Error(`trust_poll failed: ${this.lastDiagnostic}`);
    }
  }

  /** The resource's state: 1 stopped, 2 running, 3 paused, 4 faulted. */
  state() {
    return this.exports.trust_resource_state() >>> 0;
  }

  /**
   * Runs the instance for `ns` of a stepped clock: a pass, then the clock moved to the deadline of the pass's wait,
   * until the time has passed or the instance asked to be reset, as a co-simulation advances its virtual clock.
   */
  runFor(ns) {
    const end = this.clock.now + BigInt(ns);
    for (let idle = 0; ; ) {
      this.poll();
      if (this.clock.now >= end || this.resetAsked) {
        return;
      }
      const deadline = this.deadlineNs;
      this.deadlineNs = undefined;
      if (deadline !== undefined && deadline > this.clock.now) {
        this.clock.now = deadline < end ? deadline : end;
        idle = 0;
      } else if (++idle > 10000) {
        throw new Error("the instance passes without waiting");
      }
    }
  }

  /**
   * Runs the instance where its waits block, in a worker with a `SharedLink`, until it asks to be reset, and returns
   * `requested`, the cause of the next boot. A trap throws. The thread that started the worker ends it when the
   * watchdog starves (`onWatchdog`, `onFeed`), since a call in progress cannot end itself (NX-19, `watchdog`).
   */
  runBlocking() {
    if (typeof this.link.block !== "function") {
      throw new Error("the link does not block: run the instance with a SharedLink in a worker");
    }
    while (!this.resetAsked) {
      this.poll();
    }
    return "requested";
  }

  /**
   * Runs the instance on the engine's clock in this thread's event loop: a pass, then the next at the deadline of its
   * wait or at the next request, until `stop()`, a reset or a trap, which `onEnd(why, error)` hears: `stopped`,
   * `requested` or `panic`, the last two the causes of the next boot. Its waits do not block, so it does not debug.
   */
  run(onEnd) {
    let timer;
    const end = (why, error) => {
      clearTimeout(timer);
      this.link.onWake = () => {};
      onEnd(why, error);
    };
    const pass = () => {
      try {
        this.poll();
      } catch (error) {
        end("panic", error);
        return;
      }
      if (this.resetAsked) {
        end("requested");
        return;
      }
      const deadline = this.deadlineNs;
      this.deadlineNs = undefined;
      const ms = deadline === undefined ? 0 : Number(deadline - this.clock.monotonicNs()) / 1e6;
      timer = setTimeout(pass, Math.max(0, ms));
    };
    this.link.onWake = () => {
      clearTimeout(timer);
      timer = setTimeout(pass, 0);
    };
    this.stop = () => end("stopped");
    timer = setTimeout(pass, 0);
  }

  diagnostic(text) {
    this.lastDiagnostic = text;
    this.onDiagnostic(text);
  }

  /** The bytes `ptr..ptr+len` of the instance's memory, checked; the view lives for the call only (NX-19). */
  view(ptr, len) {
    const buffer = this.exports.memory.buffer;
    const start = ptr >>> 0;
    const length = len >>> 0;
    if (start + length > buffer.byteLength) {
      throw new RangeError(`bytes ${start} to ${start + length} lie outside the instance's memory`);
    }
    return new Uint8Array(buffer, start, length);
  }

  /** Instantiates a program's module in the instance's memory and table, its entries after its own slots (NX-18). A
   * bind that fails releases the slots it took. */
  bind(code, data, stack, slots, alignment, count) {
    const module = new WebAssembly.Module(code);
    const table = this.exports.__indirect_function_table;
    const [base, end] = this.takeSlots(table, slots + count, Math.max(alignment, 1));
    const first = base + slots;
    try {
      const constant = (value) => new WebAssembly.Global({ value: "i32", mutable: false }, value | 0);
      const env = {
        memory: this.exports.memory,
        __indirect_function_table: table,
        __memory_base: constant(data),
        __table_base: constant(base),
        __stack_pointer: new WebAssembly.Global({ value: "i32", mutable: true }, stack | 0),
      };
      const program = new WebAssembly.Instance(module, { env });
      for (let entry = 0; entry < count; entry += 1) {
        const function_ = program.exports[`trust_entry_${entry}`];
        if (typeof function_ !== "function") {
          throw new Error(`the module exports no trust_entry_${entry}`);
        }
        table.set(first + entry, function_);
      }
    } catch (error) {
      this.releaseSlots(table, base, end);
      throw error;
    }
    this.bound.set(first, [base, end]);
    return first;
  }

  /** Releases the module whose entries start at `first`, and all its slots, for a later bind to take (NX-19). */
  unbind(first) {
    const range = this.bound.get(first);
    if (!range) return;
    this.bound.delete(first);
    this.releaseSlots(this.exports.__indirect_function_table, ...range);
  }

  /** Takes `count` slots of `table` at a slot that is a multiple of `step`: from the first released range that holds
   * them, or from the released range at the table's end and the slots the table grows by, or after the table's end.
   * Binding and releasing programs again and again so keeps the table at the slots of the programs bound at once. */
  takeSlots(table, count, step) {
    const length = table.length;
    const at = this.free.findIndex(([start, end]) => Math.ceil(start / step) * step + count <= end || end === length);
    const [start, end] = at < 0 ? [length, length] : this.free[at];
    const base = Math.ceil(start / step) * step;
    const taken = base + count;
    // Grows first: a table at its maximum refuses, and the released ranges stay as they were.
    if (taken > length) table.grow(taken - length);
    const rest = [];
    if (start < base) rest.push([start, base]);
    if (taken < end) rest.push([taken, end]);
    if (at < 0) this.free.push(...rest);
    else this.free.splice(at, 1, ...rest);
    return [base, taken];
  }

  /** Empties the slots `start..end` of `table` and keeps them as released, joined with the released ranges they touch. */
  releaseSlots(table, start, end) {
    for (let slot = start; slot < end; slot += 1) {
      table.set(slot, null);
    }
    const ranges = [...this.free, [start, end]].sort((one, other) => one[0] - other[0]);
    this.free = [];
    for (const [from, to] of ranges) {
      const last = this.free[this.free.length - 1];
      if (last && from <= last[1]) last[1] = Math.max(last[1], to);
      else if (from < to) this.free.push([from, to]);
    }
  }

  /** The imports of the host interface, version 1 (NX-19), as the module `trust`. */
  imports() {
    return {
      monotonic_ns: () => this.clock.monotonicNs(),
      utc_ms: () => this.clock.utcMs(),
      wake_count: () => this.link.wakeCount(),
      wait_until_ns: (deadline, observed) => this.waitUntil(BigInt.asUintN(64, deadline), observed >>> 0),
      watchdog: (ms) => {
        this.watchdogMs = ms >>> 0;
        this.fedNs = this.clock.monotonicNs();
        this.onWatchdog(this.watchdogMs);
        return 0;
      },
      feed: () => {
        this.fedNs = this.clock.monotonicNs();
        this.onFeed();
      },
      inputs: (ptr, len) => {
        const into = this.view(ptr, len);
        into.fill(0);
        into.set(this.inputs.subarray(0, into.length));
        return 0;
      },
      outputs: (ptr, len, safe) => {
        this.outputs = { bytes: this.view(ptr, len).slice(), safe: safe === 1 };
        this.onOutputs(this.outputs.bytes, this.outputs.safe);
        return 0;
      },
      receive: (ptr, capacity, peer) => {
        const request = this.link.next();
        if (!request) {
          return 0;
        }
        if (request.length <= capacity >>> 0) {
          this.view(ptr, request.length).set(request.bytes);
        }
        this.view(peer, 19).set(request.peer);
        this.connection = request.connection;
        return request.length;
      },
      send: (ptr, len) => {
        this.onReply(decoder.decode(this.view(ptr, len)), this.connection);
        return 0;
      },
      read: (area, offset, ptr, len) => this.storage.read(area >>> 0, offset >>> 0, this.view(ptr, len)),
      write: (area, offset, ptr, len) => this.storage.write(area >>> 0, offset >>> 0, this.view(ptr, len)),
      random: (ptr, len) => {
        const into = this.view(ptr, len);
        // `getRandomValues` fills at most 65,536 bytes at a time.
        for (let at = 0; at < into.length; at += 65536) {
          crypto.getRandomValues(into.subarray(at, Math.min(at + 65536, into.length)));
        }
      },
      bind: (code, len, data, stack, slots, alignment, count) => {
        try {
          return this.bind(this.view(code, len).slice(), data, stack, slots >>> 0, alignment >>> 0, count >>> 0);
        } catch (error) {
          this.diagnostic(`bind: ${error.message}`);
          return 0;
        }
      },
      unbind: (first) => this.unbind(first >>> 0),
      reset: () => {
        this.resetAsked = true;
      },
      diagnostic: (ptr, len) => this.diagnostic(decoder.decode(this.view(ptr, len))),
    };
  }

  /**
   * `wait_until_ns`: 1 at `deadline`, 0 at once when the wake count is no longer `observed` or a request waits. A
   * link that blocks waits here; one that does not returns 0 and leaves the deadline for its driver (NX-19).
   */
  waitUntil(deadline, observed) {
    for (;;) {
      if (observed !== this.link.wakeCount() || this.link.pending()) {
        return 0;
      }
      const now = this.clock.monotonicNs();
      if (deadline <= now) {
        return 1;
      }
      if (typeof this.link.block !== "function") {
        this.deadlineNs = deadline;
        return 0;
      }
      this.link.block(Number(deadline - now) / 1e6, observed);
    }
  }
}
