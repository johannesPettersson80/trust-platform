// The symbol and the colour of everything on the panel (specification 25 §5.4). A colour names a
// protocol or a state and never decorates; `panel.css` gives every name its value for dark, light
// and high-contrast themes.

import React from "react";
import {
  Activity,
  ArrowLeftRight,
  AudioWaveform,
  Cable,
  CircuitBoard,
  Cpu,
  Crosshair,
  Factory,
  Fingerprint,
  FlaskConical,
  Gauge,
  Globe,
  Hash,
  LayoutDashboard,
  type LucideIcon,
  MessageSquare,
  Monitor,
  Network,
  Plug,
  Radio,
  Server,
  Share2,
  ToggleRight,
  Waypoints,
} from "lucide-react";

import type { ItemSymbol, Runtime, Tone } from "./types";

interface Look {
  icon: LucideIcon;
  /** The colour's name in `panel.css`. */
  hue: string;
}

const LOOKS: Record<string, Look> = {
  mqtt: { icon: MessageSquare, hue: "mqtt" },
  ethercat: { icon: Crosshair, hue: "ethercat" },
  modbus: { icon: Server, hue: "modbus" },
  modbus_tcp: { icon: Server, hue: "modbus" },
  modbus_rtu: { icon: Activity, hue: "modbus" },
  opcua: { icon: Share2, hue: "opcua" },
  opcua_client: { icon: Share2, hue: "opcua" },
  ads: { icon: ArrowLeftRight, hue: "ads" },
  ads_server: { icon: ArrowLeftRight, hue: "ads" },
  s7: { icon: Cpu, hue: "s7" },
  enip: { icon: Network, hue: "enip" },
  enip_msg: { icon: Network, hue: "enip" },
  can: { icon: Cable, hue: "can" },
  gpio: { icon: ToggleRight, hue: "pins" },
  analog: { icon: Gauge, hue: "pins" },
  pwm: { icon: AudioWaveform, hue: "pins" },
  counter: { icon: Hash, hue: "pins" },
  simulated: { icon: FlaskConical, hue: "simulated" },
  loopback: { icon: FlaskConical, hue: "simulated" },
  plant: { icon: Factory, hue: "simulated" },
  mesh: { icon: Waypoints, hue: "mesh" },
  zenoh: { icon: Waypoints, hue: "mesh" },
  web: { icon: LayoutDashboard, hue: "web" },
  discovery: { icon: Radio, hue: "web" },
  runtime_cloud: { icon: Globe, hue: "mesh" },
  federation: { icon: Globe, hue: "mesh" },
  openot: { icon: Fingerprint, hue: "mesh" },
  tcp: { icon: Plug, hue: "socket" },
  tcp_server: { icon: Plug, hue: "socket" },
  udp: { icon: Plug, hue: "socket" },
};

const OTHER: Look = { icon: Plug, hue: "socket" };

const RUNTIMES: Record<Runtime["icon"], Look> = {
  simulator: { icon: FlaskConical, hue: "simulated" },
  computer: { icon: Monitor, hue: "computer" },
  chip: { icon: Cpu, hue: "chip" },
};

/** The look of a protocol. */
export function protocolLook(protocol: string): Look {
  return LOOKS[protocol.replace(/-/g, "_")] ?? OTHER;
}

/** The look of a runtime. */
export function runtimeLook(icon: Runtime["icon"]): Look {
  return RUNTIMES[icon] ?? RUNTIMES.computer;
}

/** The look of a computer, or of a board without truST. */
export function computerLook(chip: boolean): Look {
  return chip ? { icon: CircuitBoard, hue: "chip" } : RUNTIMES.computer;
}

/** The look of an item, by what Rust says that it is. */
export function symbolLook(symbol: ItemSymbol): Look {
  switch (symbol.kind) {
    case "runtime":
      return runtimeLook(symbol.icon);
    case "computer":
      return computerLook(symbol.chip);
    default:
      return protocolLook(symbol.protocol);
  }
}

/** The tinted square with the symbol of an item. */
export function Badge({ look, size = "m" }: { look: Look; size?: "s" | "m" | "l" }) {
  const Icon = look.icon;
  return (
    <span className={`badge badge-${size} hue-${look.hue}`} aria-hidden="true">
      <Icon size={size === "l" ? 24 : size === "m" ? 20 : 16} strokeWidth={1.8} />
    </span>
  );
}

/** A line whose parts are joined by dots, such as `Raspberry Pi 5 · Linux aarch64`. A part that has no room is
 *  left out whole. */
export function Parts({
  line = "",
  className,
  title,
}: {
  line?: string;
  className: string;
  title?: string;
}) {
  return (
    <span className={`parts ${className}`} title={title}>
      {line.split(/(?=· )/).map((part, index) => (
        <span key={index}>{part}</span>
      ))}
    </span>
  );
}

/** The dot in front of a state's word. Its meaning is always in the word beside it. */
export function Dot({ tone, live = false }: { tone: Tone; live?: boolean }) {
  return <span className="dot" data-tone={tone} data-live={live} aria-hidden="true" />;
}
