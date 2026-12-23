// The canvas (specification 25 §5.11): the plant, drawn as its wiring. This module owns the view
// geometry only: panning, zooming, what the user moved or unfolded, and moving the focus with
// the arrow keys. What is drawn comes from the view, and where it is drawn from `plan`.

import React from "react";
import {
  Background,
  BackgroundVariant,
  type Node,
  type NodeProps,
  Panel,
  ReactFlow,
  type ReactFlowInstance,
  ReactFlowProvider,
  useStore,
  type Viewport,
  ViewportPortal,
} from "@xyflow/react";
import { Maximize, Minus, Plus, RotateCcw } from "lucide-react";

import type { Action, DevicesView, Slot } from "../types";
import { ComputerBox, DeviceCard, FoldedCard, GroupFrame, PlcCard, VacantPlace } from "./cards";
import { type Box, type PlcPlace, type Plan, planCanvas, type Point } from "./plan";
import { Wires } from "./wires";

/** Below this zoom a card shows its name and state only. */
const FAR = 0.62;
/** The canvas never opens smaller than this: every name must be readable. */
const READABLE = 0.66;
/** Nor larger than this: a plant of one PLC is no poster. */
const LARGEST = 1.12;
/** The free space around what the canvas goes to, on screen. */
const MARGIN = 28;
/** An item that is nearer to the edge than this is brought to the middle. */
const EDGE = 48;
/** What stays free on both sides beside the plan's own margin, so that nothing lies under the zoom buttons. */
const TOOLS = 32;
/** How far the canvas moves under a hand that only clicks. */
const STIR = 4;
const ZOOM = { min: 0.2, max: 1.8, step: 1.25 };

/** The largest zoom at which the whole plan is in a window of this size. */
const fitting = (window: { w: number; h: number }, area: Box) =>
  Math.min((window.w - 2 * TOOLS) / area.w, window.h / area.h);

/** Whether a window of this size shows a part of `area` from there. */
const inSight = (window: { w: number; h: number }, area: Box, { x, y, zoom }: Viewport) =>
  x + area.x * zoom < window.w &&
  x + (area.x + area.w) * zoom > 0 &&
  y + area.y * zoom < window.h &&
  y + (area.y + area.h) * zoom > 0;

/** What the user did to the picture, kept with the project. */
export interface CanvasMemory {
  moved: Record<string, Point>;
  toggled: string[];
  /** Where the user left the canvas, once they moved or zoomed it; without it the canvas shows everything. */
  at?: Viewport;
}

export const NO_MEMORY: CanvasMemory = { moved: {}, toggled: [] };

/** A request to bring an item into view; a new object brings it into view again. */
export interface Reveal {
  item: string;
}

interface CardData extends Record<string, unknown> {
  render: () => React.ReactNode;
}

function CardNode({ data }: NodeProps<Node<CardData>>) {
  return <>{data.render()}</>;
}

const NODE_TYPES = { card: CardNode };

function node(
  id: string,
  box: Box,
  draggable: boolean,
  z: number,
  render: () => React.ReactNode,
  /** Whether only the buttons on it take the pointer, so that a drag beside them moves the canvas. */
  open = false,
) {
  return {
    id,
    type: "card",
    position: { x: box.x, y: box.y },
    width: box.w,
    height: box.h,
    draggable,
    zIndex: z,
    // React Flow takes the pointer away from a node that it can neither move, select nor connect.
    style: { pointerEvents: open ? ("none" as const) : ("all" as const) },
    data: { render },
  };
}

/** The place of an item, whatever it is drawn as. */
function placeOf(plan: Plan, item: string): Box | undefined {
  return (
    plan.plcs.find((plc) => plc.id === item)?.box ??
    plan.cards.find((card) => card.folded === undefined && card.card.item === item)?.box ??
    plan.cards.find((card) => card.folded?.cards.some((hidden) => hidden.item === item))?.box ??
    plan.computers.find((place) => place.computer.id === item)?.box ??
    plan.plcs.find(({ runtime }) =>
      [...runtime.built_in, ...runtime.services].some((service) => service.item === item),
    )?.box ??
    plan.cards.find((card) => card.card.connection === item)?.box ??
    plan.shared.find(({ wires }) => wires.some(({ connections }) => connections.includes(item)))?.box
  );
}

/** The upper edge of the frame that a runtime's card stands in. */
function headOf(plan: Plan, { box }: PlcPlace): number {
  const frames = [...plan.computers, ...plan.frames].filter(
    ({ box: frame }) =>
      frame.x <= box.x && frame.y <= box.y && frame.x + frame.w >= box.x + box.w && frame.y + frame.h >= box.y,
  );
  return Math.min(box.y, ...frames.map(({ box: frame }) => frame.y));
}

/** The card that an arrow key reaches from `from`: the nearest one in that direction. */
export function neighbour(
  boxes: { id: string; box: Box }[],
  from: string,
  key: string,
): string | undefined {
  const start = boxes.find((entry) => entry.id === from)?.box;
  if (start === undefined) {
    return undefined;
  }
  const middle = (box: Box) => ({ x: box.x + box.w / 2, y: box.y + box.h / 2 });
  const origin = middle(start);
  let best: { id: string; far: number } | undefined;
  for (const { id, box } of boxes) {
    const at = middle(box);
    const [dx, dy] = [at.x - origin.x, at.y - origin.y];
    const [ahead, aside] =
      key === "ArrowRight"
        ? [dx, dy]
        : key === "ArrowLeft"
          ? [-dx, dy]
          : key === "ArrowDown"
            ? [dy, dx]
            : [-dy, dx];
    if (id === from || ahead <= 8) {
      continue;
    }
    const far = ahead + 2.5 * Math.abs(aside);
    if (best === undefined || far < best.far) {
      best = { id, far };
    }
  }
  return best?.id;
}

interface CanvasProps {
  view: DevicesView;
  memory: CanvasMemory;
  selected?: string;
  reveal?: Reveal;
  /** The action that runs on an item now. */
  busy: (item: string) => string | undefined;
  onMemory: (memory: CanvasMemory) => void;
  onSelect: (id: string | undefined) => void;
  /** Runs the button on the card of `item`; `at` is the place for its question. */
  onAction: (action: Action, item: string, at: Point) => void;
  /** Asks for the menu of an item, at a place in the window. */
  onMenu: (item: string, at: Point) => void;
  /** Adds something to the runtime `item`; `at` is the place for a menu. */
  onAdd: (slot: Slot, item: string, at: Point) => void;
}

/** The canvas with its zoom controls. */
export function Canvas(props: CanvasProps) {
  return (
    <ReactFlowProvider>
      <Plant {...props} />
    </ReactFlowProvider>
  );
}

function Plant({
  view,
  memory,
  selected,
  reveal,
  busy,
  onMemory,
  onSelect,
  onAction,
  onMenu,
  onAdd,
}: CanvasProps) {
  const [drag, setDrag] = React.useState<{ id: string; by: Point } | undefined>(undefined);
  const [flow, setFlow] = React.useState<ReactFlowInstance<Node<CardData>> | undefined>(undefined);
  const frame = React.useRef<HTMLDivElement>(null);
  const toggled = React.useMemo(() => new Set(memory.toggled), [memory.toggled]);
  const moved = React.useMemo(
    () => (drag === undefined ? memory.moved : { ...memory.moved, [drag.id]: drag.by }),
    [memory.moved, drag],
  );
  const plan = React.useMemo(
    () => planCanvas(view, { toggled, moved }),
    [view, toggled, moved],
  );
  const planRef = React.useRef(plan);
  planRef.current = plan;

  const toggle = (branch: string) => {
    const next = new Set(toggled);
    if (!next.delete(branch)) {
      next.add(branch);
    }
    onMemory({ ...memory, toggled: [...next] });
  };
  /** The branch that the user has just opened or folded, until it is drawn that way. */
  const pressed = React.useRef<string | undefined>(undefined);
  const press = (branch: string) => {
    pressed.current = branch;
    toggle(branch);
  };

  const show = React.useCallback(
    (box: Box, zoom: number, duration: number) => {
      void flow?.setCenter(box.x + box.w / 2, box.y + box.h / 2, {
        zoom,
        duration: unhurried(duration),
      });
    },
    [flow],
  );
  const size = () => ({
    w: frame.current?.clientWidth ?? 0,
    h: frame.current?.clientHeight ?? 0,
  });
  /** Shows the plant at the largest size that fits and is readable; a small one in the middle. */
  const open = React.useCallback(
    (least: number, duration: number) => {
      const { w, h } = size();
      const { area, plcs, vacancies } = planRef.current;
      if (flow === undefined || w === 0 || h === 0) {
        return;
      }
      const zoom = Math.min(LARGEST, Math.max(least, fitting({ w, h }, area)));
      // A plant that is wider than the window is shown with its first runtime in the middle, as far as there
      // is something beside it.
      const first = (plcs[0] ?? vacancies[0])?.box ?? area;
      const spare = w - area.w * zoom;
      const left = w / 2 - (first.x + first.w / 2 - area.x) * zoom;
      const x = (spare > 0 ? spare / 2 : Math.min(0, Math.max(spare, left))) - area.x * zoom;
      const y = Math.max(0, (h - area.h * zoom) * 0.42) - area.y * zoom;
      void flow.setViewport({ x, y, zoom }, { duration: unhurried(duration) });
    },
    [flow],
  );
  /** What the picture shows: the whole plant, the item that was asked for, or what the user chose. */
  const shown = React.useRef<"plant" | "item" | "choice">("plant");
  /** Where the canvas was when the user took hold of it. */
  const held = React.useRef({ x: 0, y: 0, zoom: 1 });
  /** Shows the whole plant when every card stays easy to read, and says whether it did. */
  const whole = React.useCallback(
    (least: number): boolean => {
      if (fitting(size(), planRef.current.area) < least) {
        return false;
      }
      shown.current = "plant";
      open(least, 320);
      return true;
    },
    [open],
  );
  const opened = React.useRef(false);
  React.useEffect(() => {
    if (flow === undefined || opened.current || plan.computers.length === 0) {
      return;
    }
    opened.current = true;
    const { at } = memory;
    if (at !== undefined && inSight(size(), plan.area, at)) {
      shown.current = "choice";
      void flow.setViewport(at);
    } else {
      open(READABLE, 0);
    }
  }, [flow, open, plan]);
  /** Keeps where the user left the canvas, or, without a place, that it shows everything. */
  const keep = (at?: Viewport) => {
    const before = memory.at;
    if (at?.x !== before?.x || at?.y !== before?.y || at?.zoom !== before?.zoom) {
      onMemory({ ...memory, at });
    }
  };

  // An item inside a folded branch is unfolded before it is shown.
  React.useEffect(() => {
    if (reveal === undefined || flow === undefined) {
      return;
    }
    const folded = planRef.current.cards.find((card) =>
      card.folded?.cards.some((hidden) => hidden.item === reveal.item),
    )?.folded;
    if (folded !== undefined) {
      toggle(folded.id);
    }
    waiting.current = reveal.item;
  }, [reveal, flow]);
  /** Whether the whole box is in view, large enough to read, and `margin` away from the edge. */
  const sees = React.useCallback(
    (box: Box, margin: number): boolean => {
      const { w, h } = size();
      const { x, y, zoom } = flow?.getViewport() ?? { x: 0, y: 0, zoom: 0 };
      const [left, top] = [box.x * zoom + x - margin, box.y * zoom + y - margin];
      const [right, bottom] = [
        left + box.w * zoom + 2 * margin,
        top + box.h * zoom + 2 * margin,
      ];
      return zoom >= READABLE && left >= 0 && top >= 0 && right <= w && bottom <= h;
    },
    [flow],
  );
  // It is brought into view once it is drawn: what was just added comes with a later view. While the whole
  // plant is in view, or the item is well inside it, nothing moves. Else the whole plant is shown as long as it
  // can be read, and otherwise the item in the middle.
  const waiting = React.useRef<string | undefined>(undefined);
  React.useEffect(() => {
    const box = waiting.current === undefined ? undefined : placeOf(plan, waiting.current);
    if (box === undefined || flow === undefined) {
      return;
    }
    waiting.current = undefined;
    if (sees(planRef.current.area, 0) || sees(box, EDGE)) {
      return;
    }
    if (shown.current === "choice" || !whole(READABLE)) {
      shown.current = "item";
      show(box, Math.max(0.95, Math.min(1.2, flow.getZoom())), 380);
    }
  }, [reveal, flow, plan, sees, show, whole]);
  // So is what a later view adds, until the user moves the canvas.
  React.useEffect(() => {
    if (opened.current && shown.current !== "choice" && waiting.current === undefined) {
      whole(READABLE);
    }
  }, [plan.area.w, plan.area.h, whole]);
  // A branch that is too large for that is shown from its runtime down, as wide as it can be read;
  // one that the user folded stays where they can open it again.
  React.useEffect(() => {
    const branch = pressed.current;
    if (branch === undefined || flow === undefined) {
      return;
    }
    const group = plan.groups.find((place) => place.branch.id === branch)?.box;
    const folded = plan.cards.find((place) => place.folded?.id === branch)?.box;
    if (group === undefined && folded === undefined) {
      return;
    }
    pressed.current = undefined;
    if (whole(READABLE)) {
      return;
    }
    shown.current = "item";
    if (group === undefined) {
      keepInView(folded);
      return;
    }
    const runtime = plan.plcs.find((place) =>
      place.runtime.branches.some((candidate) => candidate.id === branch),
    );
    const { w } = size();
    const zoom = Math.max(READABLE, Math.min(1, (w - 2 * MARGIN) / group.w));
    void flow.setViewport(
      {
        x: w / 2 - (group.x + group.w / 2) * zoom,
        y: MARGIN - (runtime === undefined ? group.y : headOf(plan, runtime)) * zoom,
        zoom,
      },
      { duration: unhurried(320) },
    );
  }, [plan, flow, whole]);
  // The shelf and the panel at the right take their place from the canvas, and give it back. Until
  // the user moves it, it goes on showing the whole plant, and does not stir when nothing of that
  // is covered. When the plant is too large for that, the card that the panel is about stays visible.
  const resized = React.useRef<(less: boolean) => void>(() => undefined);
  React.useEffect(() => {
    const element = frame.current;
    if (element === null) {
      return undefined;
    }
    let [width, height] = [element.clientWidth, element.clientHeight];
    const observer = new ResizeObserver(() => {
      const less = element.clientWidth < width || element.clientHeight < height;
      [width, height] = [element.clientWidth, element.clientHeight];
      if (opened.current && waiting.current === undefined) {
        resized.current(less);
      }
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const nodes: Node<CardData>[] = [
    ...plan.computers.map((place) => ({
      ...node(
        `computer:${place.id}`,
        place.box,
        true,
        0,
        () => (
          <ComputerBox
            place={place}
            selected={place.computer.id === selected}
            busy={busy(place.computer.id)}
            onSelect={onSelect}
            onAction={(action, at) => onAction(action, place.computer.id, at)}
          />
        ),
        true,
      ),
      dragHandle: ".computer-head",
    })),
    ...plan.plcs.map((place) =>
      node(place.id, place.box, true, 2, () => (
        <PlcCard
          runtime={place.runtime}
          selected={place.id === selected}
          selectedItem={selected}
          busy={busy(place.id)}
          onSelect={onSelect}
          onAction={(action, at) => onAction(action, place.id, at)}
          onAdd={(slot, at) => onAdd(slot, place.id, at)}
        />
      )),
    ),
    ...plan.vacancies.map((place) =>
      node(place.id, place.box, false, 2, () => (
        <VacantPlace
          place={place}
          busy={busy(place.computer.id)}
          onSelect={onSelect}
          onAction={(action, at) => onAction(action, place.computer.id, at)}
        />
      )),
    ),
    ...plan.groups.map((place) =>
      node(place.id, place.box, true, 1, () => (
        <GroupFrame
          branch={place.branch}
          selected={selected !== undefined && place.branch.connection === selected}
          onToggle={() => press(place.branch.id)}
        />
      )),
    ),
    ...plan.cards.map((place) => {
      const { folded } = place;
      return node(
        place.id,
        place.box,
        false,
        2,
        folded === undefined
          ? () => (
              <DeviceCard
                card={place.card}
                selected={place.card.item === selected}
                onSelect={onSelect}
              />
            )
          : () => <FoldedCard branch={folded} onToggle={() => press(folded.id)} />,
      );
    }),
  ];

  /** What a drag to `position` moves, and how far it is then from its place. All frames of a computer move as one. */
  const dragTo = (node: string, position: Point): { id: string; by: Point } | undefined => {
    const frame = plan.computers.find((place) => `computer:${place.id}` === node);
    const place = frame ?? [...plan.plcs, ...plan.groups].find(({ id }) => id === node);
    if (place === undefined) {
      return undefined;
    }
    const id = frame?.computer.id ?? place.id;
    const before = moved[id] ?? { x: 0, y: 0 };
    return {
      id,
      by: {
        x: Math.round(before.x + position.x - place.box.x),
        y: Math.round(before.y + position.y - place.box.y),
      },
    };
  };

  const onKeyDown = (event: React.KeyboardEvent) => {
    const target = event.target as HTMLElement;
    // A button on a card leads on from the card, and one in the head of a computer from there.
    const item = target.closest(".card, .computer-head")?.querySelector<HTMLElement>(".cover")?.dataset.item ?? target.dataset.item;
    if (item === undefined || !event.key.startsWith("Arrow")) {
      return;
    }
    const boxes = [
      ...plan.computers.map(({ computer, head, box }) => ({
        id: computer.id,
        box: { ...box, w: Math.min(box.w, 348), h: head },
      })),
      ...plan.plcs.map(({ id, box }) => ({ id, box })),
      ...plan.cards
        .filter((place) => place.folded === undefined)
        .map((place) => ({ id: place.card.item, box: place.box })),
    ];
    const next = neighbour(boxes, item, event.key);
    if (next === undefined) {
      return;
    }
    event.preventDefault();
    frame.current
      ?.querySelector<HTMLElement>(`[data-item="${CSS.escape(next)}"]`)
      ?.focus({ preventScroll: true });
    keepInView(boxes.find((entry) => entry.id === next)?.box);
  };
  /** Moves the canvas just far enough that a card is visible, and draws one that is wider than the room smaller. */
  const keepInView = (box: Box | undefined) => {
    if (box === undefined || flow === undefined) {
      return;
    }
    const now = flow.getViewport();
    const { w, h } = size();
    const zoom = Math.min(now.zoom, Math.max(READABLE, (w - 32) / box.w));
    // The card's upper left corner stays where it is, and in the window when there is no room for the rest.
    const x = now.x + box.x * (now.zoom - zoom);
    const y = now.y + box.y * (now.zoom - zoom);
    const [left, right] = [box.x * zoom + x - 16, (box.x + box.w) * zoom + x + 16];
    const [high, low] = [box.y * zoom + y - 16, (box.y + box.h) * zoom + y + 16];
    const dx = left < 0 ? -left : right > w ? -Math.min(right - w, left) : 0;
    const dy = high < 0 ? -high : low > h ? -Math.min(low - h, high) : 0;
    if (dx !== 0 || dy !== 0 || zoom !== now.zoom) {
      void flow.setViewport({ x: x + dx, y: y + dy, zoom }, { duration: unhurried(160) });
    }
  };
  /** Whether nothing of the plant is outside the window or behind another pane. */
  const inView = (): boolean => {
    if (flow === undefined) {
      return false;
    }
    const { x, y, zoom } = flow.getViewport();
    const { w, h } = size();
    const { area } = plan;
    const [left, top] = [x + area.x * zoom, y + area.y * zoom];
    return left >= 0 && top >= 0 && left + area.w * zoom <= w && top + area.h * zoom <= h;
  };
  resized.current = (less) => {
    const settled = shown.current === "choice" || (less && shown.current === "plant" && inView());
    if (!settled && whole(READABLE)) {
      return;
    }
    if (less && selected !== undefined) {
      keepInView(placeOf(plan, selected));
    }
  };

  /** The menu of the card under the pointer, or of the focused one when a key asked for it. */
  const onContextMenu = (event: React.MouseEvent) => {
    event.preventDefault();
    const target = event.target as HTMLElement;
    const card =
      target.closest<HTMLElement>("[data-item]") ??
      target.closest(".react-flow__node")?.querySelector<HTMLElement>("[data-item]");
    const item = card?.dataset.item;
    if (card === null || card === undefined || item === undefined) {
      return;
    }
    const box = card.getBoundingClientRect();
    const byKey = event.clientX === 0 && event.clientY === 0;
    onMenu(
      item,
      byKey
        ? { x: box.left + 24, y: box.top + 24 }
        : { x: event.clientX, y: event.clientY },
    );
  };

  const zoom = (by: number) => {
    shown.current = "choice";
    void flow?.zoomTo(flow.getZoom() * by, { duration: unhurried(140) });
  };
  const tidy = Object.keys(memory.moved).length > 0;
  return (
    <div className="canvas" ref={frame} onKeyDown={onKeyDown} onContextMenu={onContextMenu}>
      <ReactFlow<Node<CardData>>
        nodes={nodes}
        edges={[]}
        nodeTypes={NODE_TYPES}
        onInit={setFlow}
        minZoom={ZOOM.min}
        maxZoom={ZOOM.max}
        panOnScroll
        zoomOnDoubleClick={false}
        nodesConnectable={false}
        nodesFocusable={false}
        elementsSelectable={false}
        nodeDragThreshold={4}
        deleteKeyCode={null}
        proOptions={{ hideAttribution: true }}
        onPaneClick={() => onSelect(undefined)}
        onMoveStart={(event, viewport) => {
          held.current = viewport;
          if (event?.type === "wheel") {
            shown.current = "choice";
          }
        }}
        onMove={(event, { x, y, zoom: now }) => {
          // Without an event the canvas moves itself, and a click on a card takes hold of it without moving it.
          const from = held.current;
          if (event !== null && (now !== from.zoom || Math.hypot(x - from.x, y - from.y) > STIR)) {
            shown.current = "choice";
          }
        }}
        onMoveEnd={(_, now) => {
          if (shown.current === "choice") {
            keep(now);
          }
        }}
        onNodeDragStart={() => {
          shown.current = "choice";
        }}
        onNodeDrag={(_, dragged) => setDrag(dragTo(dragged.id, dragged.position))}
        onNodeDragStop={() => {
          if (drag !== undefined) {
            const at = flow?.getViewport();
            onMemory({ ...memory, moved: { ...memory.moved, [drag.id]: drag.by }, at });
          }
          setDrag(undefined);
        }}
      >
        <Background variant={BackgroundVariant.Dots} gap={22} size={1.2} />
        <Distance frame={frame} />
        <ViewportPortal>
          <Wires plan={plan} selected={selected} onSelect={onSelect} />
        </ViewportPortal>
        <Panel position="top-right" className="zoom">
          <button
            type="button"
            aria-label="Zoom in"
            title="Zoom in"
            onClick={() => zoom(ZOOM.step)}
          >
            <Plus size={16} aria-hidden="true" />
          </button>
          <button
            type="button"
            aria-label="Zoom out"
            title="Zoom out"
            onClick={() => zoom(1 / ZOOM.step)}
          >
            <Minus size={16} aria-hidden="true" />
          </button>
          <button
            type="button"
            aria-label="Show everything"
            title="Show everything"
            onClick={() => {
              shown.current = "plant";
              keep();
              open(ZOOM.min, 220);
            }}
          >
            <Maximize size={15} aria-hidden="true" />
          </button>
          {tidy && (
            <button
              type="button"
              aria-label="Tidy up"
              title="Tidy up: put everything back in its place"
              onClick={() => onMemory({ ...memory, moved: {} })}
            >
              <RotateCcw size={15} aria-hidden="true" />
            </button>
          )}
        </Panel>
      </ReactFlow>
    </div>
  );
}

/** How long a movement of the canvas takes: no time for whoever asked their system for less motion. */
function unhurried(duration: number): number {
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : duration;
}

/** Tells the style sheet how far away the plant is, so that a distant card shows less. */
function Distance({ frame }: { frame: React.RefObject<HTMLDivElement | null> }) {
  const far = useStore((state) => state.transform[2] < FAR);
  React.useLayoutEffect(() => {
    frame.current?.setAttribute("data-far", String(far));
  }, [far, frame]);
  return null;
}
