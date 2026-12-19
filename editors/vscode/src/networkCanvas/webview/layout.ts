// Deterministic nested layout: Host > [Container] > Runtime > Endpoint.
// Computes sizes bottom-up and emits React Flow nodes (with parentId + relative
// positions) and edges. No overlap by construction; the canvas pans/zooms.
import { MarkerType, type Edge, type Node } from "@xyflow/react";
import { plantModelDescriptor } from "../plant/modelDescriptors";
import { qualifiedPlantLiveSample } from "../plant/liveEvidence";
import { plantMatchesSearch } from "../plant/search";
import { plantStatePresentation } from "../plant/nodeState";
import { protocolColor, protocolName } from "./protocolMeta";
import { t } from "./theme";
import type { NCAddDraft, NCAddOptions, NCEndpoint, NCGraph, NCHost, NCLink, NCRuntime } from "./types";

const EP_W = 134;
const EP_H = 88;
const EP_GAP = 10;
// §10.2 EtherCAT segment: configured slaves render as compact child rows inside the (taller)
// endpoint node — containment = ownership, so no wires. The runtime grows to its tallest endpoint.
const SLAVE_ROW_H = 17;

function slaveCount(ep: NCEndpoint): number {
  return ep.protocol === "ethercat" && ep.children ? ep.children.length : 0;
}
function endpointHeight(ep: NCEndpoint): number {
  return EP_H + slaveCount(ep) * SLAVE_ROW_H;
}
const RT_PAD = 12;
const RT_HEADER = 64; // title-over-status header: full-width name (wraps, no truncation) + a status-pill row
const MIN_RT_W = 228;
const HOST_PAD = 12;
const HOST_HEADER = 60; // title-over-status header: hostname on its own row + a reachability-pill row
const MIN_COMPUTER_W = 344;
const CT_PAD = 14;
const CT_HEADER = 40;
const STACK_GAP = 18;
const HOST_GAP = 56;
const EXT_W = 230;
const EXT_H = 74;
// §5.2 Edit cells belong in the body of the frame they extend.
const HOST_SLOT_H = 92;
const SIGNAL_SLOT_H = 40;
const CONTROL_LANE = 32;
const CONTROL_LABEL_H = 24;

interface Sized {
  w: number;
  h: number;
}

// Every frame has a known size. React Flow drops its measured bounds when a
// refresh replaces a node. An unchanged DOM size never fires ResizeObserver
// again, so relying on CSS alone can leave the entire graph hidden.
function frameSize(width: number, height: number) {
  return { width, height, measured: { width, height }, style: { width, height } };
}

// React Flow fits nodes only. When the last wire has no bus or external
// frame below it, include the bottom of its badge without drawing a node.
export function wireBounds(nodes: Node[], edges: Edge[]): Node | undefined {
  let lane = -Infinity;
  for (const { data } of edges) {
    if (typeof data?.centerY === "number") lane = Math.max(lane, data.centerY);
  }
  const bottom = lane + 12;
  const frame = nodes.find((node) => !node.parentId);
  if (!frame || nodes.some((node) => !node.parentId && node.position.y + (node.height ?? 0) >= bottom)) {
    return undefined;
  }
  return {
    id: "bounds:wire-lanes", hidden: true, data: {},
    position: { x: frame.position.x, y: bottom }, ...frameSize(1, 1),
  };
}

// Keep the caption in a free span above the bus even if a member leaves.
function meshLabelX(width: number, anchors: number[], draft: boolean): number {
  const radius = draft ? 72 : 48;
  const centre = width / 2;
  const bounds = [0, ...anchors.sort((a, b) => a - b), width];
  const spaces: number[] = [];
  for (let i = 1; i < bounds.length; i++) {
    const left = bounds[i - 1] + radius;
    const right = bounds[i] - radius;
    if (left <= right) spaces.push(Math.max(left, Math.min(centre, right)));
  }
  return spaces.sort((a, b) => Math.abs(a - centre) - Math.abs(b - centre))[0] ?? centre;
}

// Keep a short strip in report order. A long strip wraps, with the connected
// tiles against the lower edge so their wires never run through other tiles.
function runtimeGrid(
  rt: NCRuntime, linked: ReadonlySet<string>, tileW: number,
  add: NCAddOptions | undefined, denseEdit: boolean, editUnavailable?: string
) {
  const cells = rt.endpoints.map((ep) => ({
    lastRow: linked.has(ep.id),
    height: endpointHeight(ep) + (add?.connections[ep.id] ? SIGNAL_SLOT_H : 0),
    position: { x: 0, y: 0 },
  }));
  for (let i = 0; i < (rt.plants?.length ?? 0); i++) {
    cells.push({ lastRow: false, height: EP_H, position: { x: 0, y: 0 } });
  }
  if (add?.menu) cells.push({ lastRow: true, height: EP_H, position: { x: 0, y: 0 } });
  // Keep the plus after the existing connections, even when the row wraps.
  const columns = cells.length <= (denseEdit && add?.menu ? 3 : 4) ? cells.length : Math.max(
    cells.filter((cell) => cell.lastRow).length, Math.ceil(Math.sqrt(cells.length * 1.5))
  );
  const ordered = columns === cells.length ? cells : [
    ...cells.filter((cell) => !cell.lastRow), ...cells.filter((cell) => cell.lastRow),
  ];
  const rows: (typeof cells)[] = [];
  for (let end = ordered.length; end > 0; end -= columns) {
    rows.unshift(ordered.slice(Math.max(0, end - columns), end));
  }
  const width = Math.max(columns * (tileW + EP_GAP) - EP_GAP + 2 * RT_PAD, MIN_RT_W);
  let y = RT_HEADER + (rt.controlAddress || rt.cycle ? 21 : 0) + RT_PAD;
  // The runtime's Edit note wraps above its existing tiles. Leave space
  // for word boundaries and a second line of title on a narrow board.
  const noteHeight = editUnavailable
    ? 36 + 15 * Math.ceil(editUnavailable.length * 9 / (width - 48))
    : 0;
  if (rows.length) y += noteHeight;
  for (const row of rows) {
    const rowX = (width - row.length * (tileW + EP_GAP) + EP_GAP) / 2;
    row.forEach((cell, index) => {
      cell.position = { x: rowX + index * (tileW + EP_GAP), y };
    });
    y += Math.max(...row.map((cell) => cell.height)) + EP_GAP;
  }
  return {
    w: width,
    h: y + (rows.length ? -EP_GAP : Math.max(EP_H, noteHeight)) + RT_PAD,
    cells,
    editUnavailable,
  };
}

function stackHeight(sizes: Sized[], header: number, pad: number): Sized {
  if (sizes.length === 0) {
    return { w: MIN_RT_W + 2 * pad, h: header + pad };
  }
  const w = Math.max(...sizes.map((s) => s.w)) + 2 * pad;
  const h =
    header + sizes.reduce((sum, s) => sum + s.h, 0) + STACK_GAP * (sizes.length - 1) + pad;
  return { w, h };
}

export interface DraftEndpoint {
  runtimeId: string;
  protocol: string;
}

function injectDraft(
  hosts: readonly NCHost[],
  draft: DraftEndpoint | undefined,
  addDraft: NCAddDraft | undefined
): readonly NCHost[] {
  // The draft's name, role, health, detail and words are the server's (specification 25 §5.13); placing it at the
  // drop is presentation.
  if (!draft || !addDraft) {
    return hosts;
  }
  const add = (rt: NCRuntime): NCRuntime =>
    rt.id === draft.runtimeId
      ? {
          ...rt,
          endpoints: [
            ...rt.endpoints,
            {
              ...addDraft,
              id: `draft:${draft.protocol}`,
              kind: "field",
              protocol: draft.protocol,
              // The server's draft words hold no protocol: the tile is titled with the name of the protocol dropped.
              protocolName: protocolName(draft.protocol),
              dimmed: false,
            },
          ],
        }
      : rt;
  return hosts.map((host) => ({
    ...host,
    runtimes: host.runtimes.map(add),
    containers: host.containers.map((c) => ({ ...c, runtimes: c.runtimes.map(add) })),
  }));
}

export function buildGraph(
  graph: NCGraph,
  draft?: DraftEndpoint,
  editMode = false
): { nodes: Node[]; edges: Edge[] } {
  const hostsWithDraft = injectDraft(graph.hosts, draft, graph.addDraft);
  const nodes: Node[] = [];
  const mesh = graph.meshBus;
  const drops = mesh?.drops ?? [];
  const meshItems = new Set(drops.map((drop) => drop.item));
  const linked = new Set([...meshItems, ...graph.links.flatMap((link) => [link.from, link.to])]);
  const meshPorts = new Map<string, NCEndpoint>();
  const compact = hostsWithDraft.length > 1 && hostsWithDraft.some((host) => host.runtimes.length > 1);
  const routes = hostsWithDraft.flatMap(({ id, controlRoute }) =>
    controlRoute && hostsWithDraft.some((host) => host.id === controlRoute.from)
      ? [{ to: id, route: controlRoute, width: 92 + 7 * (controlRoute.label.length + controlRoute.state.length) }]
      : []
  );
  const sourceId = routes[0]?.route.from;
  const pair = routes.length === 1 && hostsWithDraft.length === 2;
  const controlBand = routes.length > 0 && !pair;
  const denseEdit = editMode && ((compact && hostsWithDraft.length > 2) || routes.length > 0);
  const menus = editMode ? graph.addOptions : undefined;
  const tileW = compact ? 114 : EP_W;
  const hostGap = pair ? routes[0].width + 44 : compact ? 24 : HOST_GAP;
  const wiredRuntime = (rt: NCRuntime) =>
    linked.has(rt.id) || rt.endpoints.some((ep) => linked.has(ep.id));
  const grids = new Map<NCRuntime, ReturnType<typeof runtimeGrid>>();
  function sizeRuntime(rt: NCRuntime) {
    const saved = grids.get(rt);
    if (saved) return saved;
    const grid = runtimeGrid(rt, linked, tileW, menus?.[rt.id], denseEdit, editMode ? graph.editUnavailable?.[rt.id] : undefined);
    grids.set(rt, grid);
    return grid;
  }
  const knownIds = new Set<string>();
  const endpointCx = new Map<string, number>(); // absolute centre-x, for bus drops
  const endpointDimmed = new Map<string, boolean>();

  // Lay out a runtime group + its endpoint child nodes at (ox, oy) relative to
  // its parent group. parentAbsX = the parent group's absolute x. Returns size.
  function emitRuntime(
    rt: NCRuntime,
    parentId: string,
    ox: number,
    oy: number,
    parentAbsX: number,
    containerTag?: string
  ): Sized {
    const size = sizeRuntime(rt);
    const add = menus?.[rt.id];
    // A runtime policy connects at the frame's corner, clear of the mesh
    // and fieldbus ports in the middle of the tiles above it.
    const portX = 2 * RT_PAD;
    endpointCx.set(rt.id, parentAbsX + ox + portX);
    nodes.push({
      id: rt.id,
      type: "runtime",
      parentId,
      position: { x: ox, y: oy },
      data: {
        label: rt.name,
        editUnavailable: size.editUnavailable,
        emptyHint: rt.emptyHint,
        portX,
        icon: rt.icon,
        cycle: rt.cycle,
        mode: rt.mode,
        health: rt.health,
        lifecycleState: rt.lifecycleState,
        detail: rt.detail,
        endpointCount: rt.endpoints.length,
        plantCount: rt.plants?.length ?? 0,
        container: containerTag,
        controlEndpoint: rt.controlEndpoint,
        controlAddress: rt.controlAddress,
        attached: rt.attached,
        managed: rt.managed,
        managedName: rt.managedName,
        runTarget: rt.runTarget,
        identify: rt.identify,
        // The node's controls and whether a search can start from it, as the language server
        // gives them (specification 25 §5.15).
        controls: rt.controls,
        discovery: rt.discovery,
        // Its state word with its tone and pulse, and its inspector rows, worded by the server
        // (specification 25 §5.15).
        stateWord: rt.stateWord,
        statePill: rt.statePill,
        look: rt.look,
        summary: rt.summary,
        hover: rt.hover,
        plantSimulationSupported: graph.addOptions?.[rt.id]?.plant === true,
      },
      ...frameSize(size.w, size.h),
      draggable: false,
      selectable: true,
    });
    knownIds.add(rt.id);
    rt.endpoints.forEach((ep, i) => {
      knownIds.add(ep.id);
      if (meshItems.has(ep.id)) meshPorts.set(ep.id, ep);
      const { position, height } = size.cells[i];
      endpointCx.set(ep.id, parentAbsX + ox + position.x + tileW / 2);
      endpointDimmed.set(ep.id, Boolean(ep.dimmed));
      nodes.push({
        id: ep.id,
        type: "endpoint",
        parentId: rt.id,
        extent: "parent",
        position,
        data: {
          name: ep.name,
          addLabel: add?.connections[ep.id],
          protocol: ep.protocol,
          protocolName: ep.protocolName,
          kind: ep.kind,
          role: ep.role ?? "",
          detail: ep.detail,
          health: ep.health,
          runtimeHealth: rt.health,
          project: ep.project,
          dimmed: Boolean(ep.dimmed),
          live: ep.live,
          connector: ep.connector,
          params: ep.params,
          projectParams: ep.projectParams,
          formParams: ep.formParams,
          formNote: ep.formNote,
          browseTarget: ep.browseTarget,
          traffic: ep.traffic,
          adsSummary: ep.adsSummary,
          summary: ep.summary,
          // Whether it is a draft and the word of its status pill, as the server words them (specification 25 §5.15).
          draft: ep.draft,
          stateWord: ep.stateWord,
          roleWord: ep.roleWord,
          roleCaption: ep.roleCaption,
          hover: ep.hover,
          category: ep.category,
          profile: ep.profile,
          display_name: ep.display_name,
          children: ep.children,
        },
        ...frameSize(tileW, height),
        draggable: false,
      });
    });
    (rt.plants ?? []).forEach((plant, index) => {
      const nodeId = plant.draft ? plant.id : `plant:${rt.id}:${plant.id}`;
      const descriptor = plantModelDescriptor(plant.model);
      const state = plantStatePresentation(plant);
      nodes.push({
        id: nodeId,
        type: "endpoint",
        parentId: rt.id,
        extent: "parent",
        position: size.cells[rt.endpoints.length + index].position,
        data: {
          kind: "plant",
          name: plant.displayName,
          protocol: "simulated_plant",
          detail: `${descriptor.productName} · ${plant.commandSources.join(", ")} command · ${plant.feedbackTargets.join(", ")} feedback`,
          health:
            state.primary === "Running"
              ? "connected"
              : state.primary === "Faulted"
                ? "error"
                : state.primary === "Restart required"
                  ? "degraded"
                  : state.primary === "Disabled"
                    ? "disabled"
                    : "pending",
          plantId: plant.id,
          projectId: plant.projectId,
          displayName: plant.displayName,
          modelKind: descriptor.kind,
          modelName: descriptor.productName,
          startingPointName: plant.startingPointName,
          enabled: plant.enabled,
          commandSources: plant.commandSources,
          feedbackTargets: plant.feedbackTargets,
          role: "SIMULATED PLANT",
          roleWord: "SIMULATED PLANT",
          state: state.primary,
          stateWord: state.primary,
          secondaryStates: state.secondary,
          liveSample: qualifiedPlantLiveSample(plant),
          savedConfigurationRevision: plant.savedConfigurationRevision,
          activeConfigurationRevision: plant.activeConfigurationRevision,
          configuration: plant.configuration,
          dimmed: !plantMatchesSearch(
            plant,
            descriptor,
            state.primary,
            graph.searchQuery ?? ""
          ),
        },
        ...frameSize(tileW, EP_H),
        draggable: false,
        selectable: true,
      });
    });
    if (add?.menu) {
      nodes.push({
        id: `slot:add:${rt.id}`,
        type: "slot",
        parentId: rt.id,
        extent: "parent",
        position: size.cells[size.cells.length - 1].position,
        data: { label: "Add connection", slot: { add: "device", targetId: rt.id }, destination: add.destination },
        ...frameSize(tileW, EP_H),
        draggable: false,
        selectable: false,
        focusable: false,
      });
    }
    return size;
  }

  // Stack a list of runtimes vertically inside a group starting at headerY.
  function emitRuntimeStack(runtimes: NCRuntime[], parentId: string, headerY: number, pad: number, parentAbsX: number): void {
    let y = headerY;
    for (const rt of runtimes) {
      const s = emitRuntime(rt, parentId, pad, y, parentAbsX);
      y += s.h + STACK_GAP;
    }
  }

  function rowWidth(items: Sized[]): number {
    return items.reduce((sum, item) => sum + item.w, 0) + STACK_GAP * Math.max(0, items.length - 1);
  }
  function hostSize(host: NCHost) {
    // On wide hosts place the unwired cards above their siblings, leaving
    // every outgoing link a straight run to the channel.
    const wrapCards = compact && host.runtimes.length > 2 && host.runtimes.some(wiredRuntime);
    const above = wrapCards ? host.runtimes.filter((rt) => !wiredRuntime(rt)) : [];
    const below = wrapCards ? host.runtimes.filter(wiredRuntime) : host.runtimes;
    const top = above.map(sizeRuntime);
    const cs = [
      ...below.map(sizeRuntime),
      ...host.containers.map((c) =>
        c.runtimes.length === 1
          ? sizeRuntime(c.runtimes[0])
          : stackHeight(c.runtimes.map(sizeRuntime), CT_HEADER, CT_PAD)
      ),
    ];
    const rowY = HOST_HEADER + (top.length ? Math.max(...top.map((item) => item.h)) + STACK_GAP : 0);
    const slot = editMode && (host.localSetup || host.computerId);
    const rowH = Math.max(slot ? EP_H : 0, ...cs.map((child) => child.h));
    const childrenW = Math.max(rowWidth(top), rowWidth(cs));
    // Reserve a real final column beside both rows of siblings. An empty
    // computer gets its first cell at the left edge, with no preceding gap.
    const slotX = HOST_PAD + childrenW + (childrenW ? STACK_GAP : 0);
    const slotW = slot ? (denseEdit ? tileW : MIN_RT_W) : 0;
    const minimum = host.computerId || host.localSetup ? MIN_COMPUTER_W : MIN_RT_W;
    const w = Math.max(minimum + 2 * HOST_PAD, slot ? slotX + slotW + HOST_PAD : childrenW + 2 * HOST_PAD);
    const contentW = slot ? childrenW + 2 * HOST_PAD : w;
    return {
      w, h: rowY + rowH + HOST_PAD, above, below,
      topX: (contentW - rowWidth(top)) / 2, rowX: (contentW - rowWidth(cs)) / 2, rowY,
      slot: slot ? { x: slotX, w: w - slotX - HOST_PAD, h: rowH } : undefined,
    };
  }

  // Keep small fleets side by side. Split wide fleets into balanced rows so
  // Fit can show the labels. Hosts with a wire stay next to the routing
  // channel, with no other frame between their ports and the channel.
  const frames = hostsWithDraft.map((host) => {
    const hostRuntimes = [...host.runtimes, ...host.containers.flatMap((c) => c.runtimes)];
    const wired = linked.has(host.id) || hostRuntimes.some(wiredRuntime);
    return { host, hostRuntimes, size: hostSize(host), wired };
  });
  // Control paths fan out from the top of the local frame. Keep the
  // program ports facing the opposite direction, towards the bottom bus.
  if (sourceId) frames.sort((a, b) => Number(b.host.id === sourceId) - Number(a.host.id === sourceId));
  const otherFrames = frames.filter((frame) => frame.host.id !== sourceId);
  const beside = controlBand && !otherFrames.some((frame) => frame.wired)
    ? otherFrames.sort((a, b) => b.size.w - a.size.w)[0]
    : undefined;
  const rowGap = controlBand ? routes.length * CONTROL_LANE + 12 : 2 * STACK_GAP;
  const totalWidth = frames.reduce((sum, frame) => sum + frame.size.w + hostGap, 0);
  const wrap = frames.length > 2 && totalWidth > 1200 && frames.some((frame) => !frame.wired);
  const upper = { w: 0, h: 0 };
  const lower = { w: 0, h: 0 };
  let wireWidth = frames.reduce((sum, frame) => sum + (frame.wired ? frame.size.w + hostGap : 0), 0);
  const placed = frames.map((frame) => {
    const { wired, size } = frame;
    const lowerRow = controlBand
      ? frame.host.id === sourceId || wired || frame === beside
      : wrap && (wired || lower.w + wireWidth < upper.w);
    const row = lowerRow ? lower : upper;
    const hostX = row.w;
    row.w += size.w + hostGap;
    row.h = Math.max(row.h, size.h);
    if (wired) wireWidth -= size.w + hostGap;
    return { ...frame, hostX, hostY: 0, row };
  });
  const addHostWidth = denseEdit ? 152 : MIN_RT_W + 2 * HOST_PAD;
  const addHostX = upper.w;
  if (editMode) {
    upper.w += addHostWidth + hostGap;
    upper.h = Math.max(upper.h, HOST_HEADER + HOST_SLOT_H);
  }
  // Fit a short unwired row above the shortest connected frame when there
  // is a tall neighbour. The two rows otherwise share the same centre.
  const shortest = placed.filter((frame) => frame.row === lower).sort((a, b) => a.size.h - b.size.h)[0];
  const stack = !controlBand && !editMode && shortest && lower.h > shortest.size.h + hostGap && upper.w <= shortest.size.w + 2 * tileW;
  const extra = stack ? Math.max(0, upper.w - hostGap - shortest.size.w) : 0;
  const fullW = stack ? lower.w + extra : Math.max(upper.w, lower.w);
  const bottom = stack ? Math.max(lower.h, shortest.size.h + hostGap + upper.h) : 0;
  const stackX = shortest?.hostX ?? 0;
  for (const frame of placed) {
    if (stack && frame.row === upper) {
      frame.hostX += stackX + (shortest.size.w + extra - upper.w + hostGap) / 2;
      frame.hostY = bottom - shortest.size.h - hostGap - upper.h;
    } else if (stack) {
      if (frame === shortest) frame.hostX += extra / 2;
      else if (frame.hostX > stackX) frame.hostX += extra;
      frame.hostY = bottom - frame.size.h;
    } else {
      frame.hostX += (fullW - frame.row.w) / 2;
      frame.hostY = frame.row === upper ? 0 : upper.h + rowGap;
    }
  }
  let maxHostH = 0;
  for (const { host, hostRuntimes, size, hostX, hostY } of placed) {
    const hostEndpointCount = hostRuntimes.reduce((sum, rt) => sum + rt.endpoints.length, 0);
    nodes.push({
      id: host.id,
      type: "host",
      position: { x: hostX, y: hostY },
      data: {
        label: host.hostname,
        computerId: host.computerId,
        computerAddress: host.computerAddress,
        localSetup: host.localSetup,
        platform: host.platform,
        sub: host.label,
        health: host.health,
        runtimeCount: hostRuntimes.length,
        endpointCount: hostEndpointCount,
        reachabilityWord: host.reachabilityWord,
        reachabilityTone: host.reachabilityTone,
        look: host.look,
        kindLabel: host.kindLabel,
        summary: host.summary,
        hover: host.hover,
      },
      ...frameSize(size.w, size.h),
      draggable: true,
      selectable: true,
    });
    knownIds.add(host.id);

    const { rowY } = size;
    let x = size.topX;
    for (const rt of size.above) {
      const s = emitRuntime(rt, host.id, x, HOST_HEADER, hostX);
      x += s.w + STACK_GAP;
    }
    x = size.rowX;
    for (const rt of size.below) {
      const s = emitRuntime(rt, host.id, x, rowY, hostX);
      x += s.w + STACK_GAP;
    }
    // Containers. §4.1b: ONE runtime per container → collapse into the runtime (a chip,
    // no second box). Only a real multi-runtime container gets a thin grouping frame.
    for (const c of host.containers) {
      if (c.runtimes.length === 1) {
        const s = emitRuntime(c.runtimes[0], host.id, x, rowY, hostX, c.name);
        x += s.w + STACK_GAP;
        continue;
      }
      const inner = stackHeight(c.runtimes.map(sizeRuntime), CT_HEADER, CT_PAD);
      nodes.push({
        id: c.id,
        type: "container",
        parentId: host.id,
        position: { x, y: rowY },
        data: { label: c.name, image: c.image, status: c.status, kindLabel: c.kindLabel, summary: c.summary, hover: c.hover },
        ...frameSize(inner.w, inner.h),
        draggable: false,
        selectable: true,
      });
      knownIds.add(c.id);
      emitRuntimeStack(c.runtimes, c.id, CT_HEADER, CT_PAD, hostX + x);
      x += inner.w + STACK_GAP;
    }

    if (size.slot) {
      const { computerId, computerAddress } = host;
      nodes.push({
        id: `slot:rt:${host.id}`,
        type: "slot",
        parentId: host.id,
        extent: "parent",
        position: { x: size.slot.x, y: rowY },
        data: {
          label: "Add runtime",
          destination: computerAddress ? `${host.hostname} · ${computerAddress}` : host.hostname,
          slot: { add: "runtime", targetId: host.id, ...(computerId ? { computerId, computerAddress } : {}) },
        },
        ...frameSize(size.slot.w, size.slot.h),
        draggable: false,
        selectable: false,
        focusable: false,
      });
    }

    maxHostH = Math.max(maxHostH, hostY + size.h);
  }

  // §5.14 One workspace menu at the end of the host row.
  if (editMode) {
    const hostX = addHostX + (fullW - upper.w) / 2;
    nodes.push({
      id: "slot:workspace",
      type: "slot",
      position: { x: hostX, y: HOST_HEADER },
      data: { label: "Add device", slot: { add: "setup" }, destination: "Workspace" },
      ...frameSize(addHostWidth, HOST_SLOT_H),
      draggable: false,
      selectable: false,
      focusable: false,
    });
    maxHostH = Math.max(maxHostH, HOST_HEADER + HOST_SLOT_H);
  }

  // Control captions are measured nodes so Fit includes the entire path.
  // Order the upper runs left to right and the return runs outside in.
  const controls = routes.map((route) => ({
    ...route,
    destination: placed.find((frame) => frame.host.id === route.to)!,
  })).sort((a, b) => a.destination.hostY - b.destination.hostY ||
    (a.destination.row === upper ? a.destination.hostX - b.destination.hostX : b.destination.hostX - a.destination.hostX));
  controls.forEach(({ route, to, destination, width }, lane) => {
    const origin = placed.find((frame) => frame.host.id === route.from)!;
    const port = (lane + 1) / (routes.length + 1);
    const startX = origin.hostX + origin.size.w * (pair ? 1 : port);
    const endX = destination.hostX + (pair ? 0 : destination.size.w / 2);
    const centreY = pair
      ? Math.min(origin.size.h, destination.size.h) / 2
      : upper.h + 6 + (lane + 0.5) * CONTROL_LANE;
    nodes.push({
      id: `control:${to}`,
      type: "control",
      data: { route, to, port, pair },
      position: { x: (startX + endX - width) / 2, y: centreY - CONTROL_LABEL_H / 2 },
      ...frameSize(width, CONTROL_LABEL_H),
      draggable: false,
      selectable: false,
      focusable: false,
      zIndex: 5,
    });
  });

  // ---- Wiring channel: each wire gets its own lane (height) so the horizontal
  // runs never overlap; mesh peers share one fabric bus. ----
  // Register external/device/peer ids up front so link filtering sees them.
  for (const ext of graph.external) {
    knownIds.add(ext.id);
  }
  // Only an actual mesh port and its external peer meet on the bus. A cloud
  // policy can name mesh as its transport and still start on a runtime.
  const meshLinks = new Map<string, NCLink[]>();
  const wireLinks: NCLink[] = [];
  for (const link of graph.links) {
    if (!knownIds.has(link.from) || !knownIds.has(link.to)) continue;
    const peer = meshPorts.has(link.from) ? link.to : meshPorts.has(link.to) ? link.from : undefined;
    if (link.protocol === "mesh" && peer && meshItems.has(peer) && !meshPorts.has(peer)) {
      // Parallel links to one peer retain their separate identities in report order.
      const links = meshLinks.get(peer) ?? [];
      links.push(link);
      meshLinks.set(peer, links);
    } else {
      wireLinks.push(link);
    }
  }
  // Left-to-right by source keeps adjacent lanes near their wires (fewer crossings).
  wireLinks.sort((a, b) => (endpointCx.get(a.from) ?? 0) - (endpointCx.get(b.from) ?? 0));

  const LANE_GAP = 26;
  const channelTop = maxHostH + 28;
  const laneBottom = channelTop + Math.max(0, wireLinks.length - 1) * LANE_GAP;
  const meshBusY = laneBottom + (wireLinks.length ? 40 : 16);
  const extY = meshPorts.size > 0 ? meshBusY + 56 : laneBottom + 32;

  function linkDimmed(link: NCLink): boolean {
    return (
      Boolean(link.dimmed) ||
      Boolean(endpointDimmed.get(link.from)) ||
      Boolean(endpointDimmed.get(link.to))
    );
  }

  function externalDimmed(extId: string): boolean {
    const connected = graph.links.filter((link) => link.from === extId || link.to === extId);
    return connected.length > 0 && connected.every(linkDimmed);
  }

  // Keep the bottom row in source order to avoid crossings between adjacent
  // ports. Preserve the report's order among counterparts of the same port.
  const hostRowW = fullW - hostGap;
  const counterRowW = graph.external.length * (EXT_W + 28) - 28;
  let extX = (hostRowW - counterRowW) / 2;
  const externalCx = new Map<string, number>();
  const sources = new Map<string, number>();
  for (const link of graph.links) {
    if (endpointCx.has(link.from)) sources.set(link.to, endpointCx.get(link.from)!);
    if (endpointCx.has(link.to)) sources.set(link.from, endpointCx.get(link.to)!);
  }
  const counterparts = [...graph.external].sort((a, b) =>
    (sources.get(a.id) ?? Infinity) - (sources.get(b.id) ?? Infinity)
  );
  for (const ext of counterparts) {
    nodes.push({
      id: ext.id,
      type: "external",
      position: { x: extX, y: extY },
      data: {
        // Its label, what it presents and its inspector rows are the server's, worded by the panel's rules
        // (specification 25 §5.15).
        label: ext.label ?? ext.name,
        sub: ext.presents ?? "",
        statePill: ext.statePill,
        kindLabel: ext.kindLabel,
        summary: ext.summary,
        hover: ext.hover,
        dimmed: Boolean(ext.dimmed) || externalDimmed(ext.id),
      },
      ...frameSize(EXT_W, EXT_H),
      draggable: true,
      selectable: true,
    });
    externalCx.set(ext.id, extX + EXT_W / 2);
    knownIds.add(ext.id);
    extX += EXT_W + 28;
  }

  function wireColor(tone: NCLink["tone"], protocol: string): string {
    if (tone === "warning") return t.warn;
    if (tone === "error") return t.danger;
    if (tone === "muted") return t.protocolMuted;
    return protocolColor(protocol);
  }

  // One cased wire per link, each on its own lane (centerY).
  const edges: Edge[] = [];
  wireLinks.forEach((link, lane) => {
    const stroke = wireColor(link.tone, link.protocol);
    const marker = { type: MarkerType.ArrowClosed, color: stroke, width: 16, height: 16 };
    // The end the arrow points at is the server's, by the link's direction (specification 25 §5.7).
    const arrow = link.arrow ?? "none";
    edges.push({
      id: link.id,
      source: link.from,
      target: link.to,
      type: "cased",
      data: {
        color: stroke,
        dashed: !link.proven,
        protocolName: link.protocolName,
        secure: link.secure,
        status: link.status,
        detail: link.detail,
        // The status and detail on hover, as the server words them (specification 25 §5.15).
        hoverText: link.hoverText,
        centerY: channelTop + lane * LANE_GAP,
        dimmed: linkDimmed(link),
      },
      markerStart: arrow === "from" ? marker : undefined,
      markerEnd: arrow === "to" ? marker : undefined,
    });
  });

  // Rust supplies the complete fabric (§5.7). Draw only visible members:
  // filtering out its connections must also hide their bus.
  if (mesh && meshPorts.size > 0) {
    const participants = drops.flatMap((drop) => {
      const port = meshPorts.get(drop.item);
      const cx = port ? endpointCx.get(drop.item) : externalCx.get(drop.item);
      if (cx === undefined) return [];
      const link = meshLinks.get(drop.item)?.shift();
      const edgeId = link?.id ?? `mesh-${drop.item}`;
      return [{ drop, cx, port, link, edgeId, handle: `h-${edgeId}` }];
    });
    const first = Math.min(...participants.map(({ cx }) => cx));
    const last = Math.max(...participants.map(({ cx }) => cx));
    const width = Math.max(last - first + 72, mesh.label ? 168 : 0);
    const minX = (first + last - width) / 2;
    nodes.push({
      id: mesh.id,
      type: "bus",
      position: { x: minX, y: meshBusY },
      data: {
        label: mesh.label ?? "",
        labelX: meshLabelX(width, participants.filter(({ port }) => port).map(({ cx }) => cx - minX), mesh.draft),
        color: mesh.draft ? t.protocolMuted : protocolColor("mesh"),
        draft: mesh.draft,
        showLabel: Boolean(mesh.label),
        handles: participants.map(({ handle, cx, port }) => ({
          id: handle,
          x: cx - minX,
          below: !port,
        })),
      },
      ...frameSize(width, 8),
      zIndex: 4,
      draggable: false,
      selectable: false,
    });
    for (const { drop, port, link, edgeId, handle } of participants) {
      const color = wireColor(drop.tone, "mesh");
      const arrowAtPeer = link && link.arrow === (link.to === drop.item ? "to" : "from");
      edges.push({
        id: edgeId,
        source: drop.item,
        target: mesh.id,
        targetHandle: handle,
        markerStart: arrowAtPeer ? { type: MarkerType.ArrowClosed, color, width: 16, height: 16 } : undefined,
        type: "cased",
        data: {
          color,
          dashed: !drop.proven,
          protocolName: link?.protocolName,
          secure: link?.secure,
          status: link?.status ?? port?.health,
          detail: link?.detail ?? port?.detail,
          hoverText: drop.hover_text,
        },
      });
    }
  }

  return { nodes, edges };
}
