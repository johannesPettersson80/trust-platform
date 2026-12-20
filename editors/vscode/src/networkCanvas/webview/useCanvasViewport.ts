import React, { useCallback, useEffect, useRef } from "react";
import type { Edge, FitViewOptions, Node } from "@xyflow/react";
import { wireBounds } from "./layout";

interface CanvasStateStore {
  getState(): unknown;
  setState(state: unknown): void;
}

interface CanvasViewportOptions {
  nodes: Node[];
  nextNodes: Node[];
  nextEdges: Edge[];
  setNodes: React.Dispatch<React.SetStateAction<Node[]>>;
  setEdges: React.Dispatch<React.SetStateAction<Edge[]>>;
  fitView(options: FitViewOptions): Promise<boolean>;
  hasBanner: boolean;
  focusTargetId: string | undefined;
  clearFocusTarget(): void;
  editMode: boolean;
  activeDrawerWidth: number;
  discoveryOpen: boolean;
  discoveryResultCount: number;
  discoveryProgressCount: number;
  discoveryScanning: boolean;
  browseOpen: boolean;
  browseTreeSize: number;
  browseLoading: boolean;
  applyResultSignature: string;
  builtNodeCount: number;
  stateStore: CanvasStateStore;
}

// Leave space for the banner and bottom controls without shrinking a busy
// fleet by a fixed fraction of the available editor width.
export function canvasFitOptions(nodeCount: number, hasBanner: boolean): FitViewOptions {
  return {
    includeHiddenNodes: true,
    padding: nodeCount <= 8 ? 0.2 : { x: "22px", top: hasBanner ? "74px" : "22px", bottom: "48px" },
  };
}

/** Owns viewport fitting and persisted manual positions; graph-domain state stays in the canvas app. */
export function useCanvasViewport(options: CanvasViewportOptions) {
  const {
    nodes,
    nextNodes,
    nextEdges,
    setNodes,
    setEdges,
    fitView: fit,
    hasBanner,
    focusTargetId,
    clearFocusTarget,
    editMode,
    activeDrawerWidth,
    discoveryOpen,
    discoveryResultCount,
    discoveryProgressCount,
    discoveryScanning,
    browseOpen,
    browseTreeSize,
    browseLoading,
    applyResultSignature,
    builtNodeCount,
    stateStore,
  } = options;
  const fitView = useCallback((options: FitViewOptions) =>
    fit({ ...options, ...canvasFitOptions(builtNodeCount, hasBanner) }), [builtNodeCount, fit, hasBanner]);
  const fitSignature = useRef("");
  const flowWrapRef = useRef<HTMLDivElement>(null);
  const nodeCount = useRef(0);
  const positions = useRef<Record<string, { x: number; y: number }>>(
    ((stateStore.getState() as { positions?: Record<string, { x: number; y: number }> } | undefined)
      ?.positions) ?? {}
  );
  // Keep only manual moves across refreshes. An added runtime can widen a host, so
  // untouched neighbours and the wire channel must follow the new layout.
  useEffect(() => {
    setNodes((previous) => {
      const dragging = new Map(previous.filter((node) => node.dragging).map((node) => [node.id, node.position]));
      return nextNodes.map((node) => {
        if (node.parentId) {
          return node;
        }
        const position = dragging.get(node.id) ?? positions.current[node.id];
        return position ? { ...node, position } : node;
      });
    });
    setEdges(nextEdges);
  }, [nextEdges, nextNodes, setEdges, setNodes]);

  // Include the owning runtime when focusing a device. Zooming the entire
  // fleet here made the selected device smaller as the inspector opened.
  const selected = nodes.find((node) => node.id === focusTargetId);
  const focusId = selected?.type === "endpoint" ? selected.parentId ?? selected.id : selected?.id;
  useEffect(() => {
    if (!focusId) {
      return;
    }
    const timers = [0, 120, 360].map((delay) =>
      setTimeout(() => void fitView({ nodes: [{ id: focusId }], duration: 220, maxZoom: 1.2 }), delay)
    );
    const clearTimer = setTimeout(clearFocusTarget, 420);
    return () => {
      timers.forEach(clearTimeout);
      clearTimeout(clearTimer);
    };
  }, [clearFocusTarget, fitView, focusTargetId, focusId]);

  // Node identity, card size and wire extent control refits. Value updates must neither
  // restart the fit nor cancel it while React Flow measures the new frames.
  const signature = JSON.stringify([
    nodes.map((node) => node.id),
    nextNodes.map((node) => [node.position.x, node.position.y, node.style?.width, node.style?.height]),
    wireBounds(nextNodes, nextEdges)?.position.y,
  ]);
  useEffect(() => {
    nodeCount.current = nodes.length;
    if (signature === fitSignature.current) return;
    fitSignature.current = signature;
    if (focusTargetId || nodeCount.current === 0) return;
    const timers = [0, 140, 420].map((delay) =>
      setTimeout(() => void fitView({ duration: 220 }), delay)
    );
    return () => timers.forEach(clearTimeout);
  }, [fitView, focusTargetId, signature, nodes.length]);

  useEffect(() => {
    const element = flowWrapRef.current;
    if (!element || typeof ResizeObserver === "undefined") {
      return;
    }
    let timer: ReturnType<typeof setTimeout> | undefined;
    const observer = new ResizeObserver(() => {
      if (timer) clearTimeout(timer);
      timer = setTimeout(() => {
        if (nodeCount.current > 0) void fitView({ duration: 200 });
      }, 140);
    });
    observer.observe(element);
    return () => {
      if (timer) clearTimeout(timer);
      observer.disconnect();
    };
  }, [fitView]);

  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const refit = () => {
      if (timer) clearTimeout(timer);
      timer = setTimeout(() => {
        if (nodeCount.current > 0) void fitView({ duration: 220 });
      }, 120);
    };
    const onVisibility = () => {
      if (!document.hidden) refit();
    };
    window.addEventListener("resize", refit);
    window.addEventListener("focus", refit);
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      if (timer) clearTimeout(timer);
      window.removeEventListener("resize", refit);
      window.removeEventListener("focus", refit);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, [fitView]);

  // Recover if a host resize or editor split leaves every rendered node outside the viewport.
  useEffect(() => {
    const nodesAreVisible = () => {
      const root = flowWrapRef.current;
      if (!root) return true;
      const rootRect = root.getBoundingClientRect();
      const elements = Array.from(root.querySelectorAll<HTMLElement>(".react-flow__node"));
      if (!elements.length) return nodeCount.current === 0;
      return elements.some((element) => {
        const rect = element.getBoundingClientRect();
        return rect.right > rootRect.left && rect.left < rootRect.right && rect.bottom > rootRect.top && rect.top < rootRect.bottom;
      });
    };
    const id = window.setInterval(() => {
      if (nodeCount.current > 0 && !nodesAreVisible()) {
        void fitView({ duration: 220 });
      }
    }, 900);
    return () => window.clearInterval(id);
  }, [fitView]);

  const previousEditMode = useRef(editMode);
  useEffect(() => {
    if (previousEditMode.current === editMode) return;
    previousEditMode.current = editMode;
    const timer = setTimeout(() => void fitView({ duration: 300 }), 70);
    return () => clearTimeout(timer);
  }, [editMode, fitView]);

  const previousDrawerWidth = useRef(0);
  useEffect(() => {
    if (previousDrawerWidth.current === activeDrawerWidth) return;
    previousDrawerWidth.current = activeDrawerWidth;
    const timer = setTimeout(() => void fitView({ duration: 320 }), 80);
    return () => clearTimeout(timer);
  }, [activeDrawerWidth, fitView]);

  useEffect(() => {
    if (!discoveryOpen || nodeCount.current === 0) return;
    const timer = setTimeout(() => void fitView({ duration: 220 }), 120);
    return () => clearTimeout(timer);
  }, [discoveryOpen, discoveryProgressCount, discoveryResultCount, discoveryScanning, fitView]);

  useEffect(() => {
    if (nodeCount.current === 0) return;
    const timers = [140, 460].map((delay) =>
      setTimeout(() => void fitView({ duration: 240 }), delay)
    );
    return () => timers.forEach(clearTimeout);
  }, [applyResultSignature, browseLoading, browseOpen, browseTreeSize, builtNodeCount, fitView]);

  const onNodeDragStop = useCallback(
    (_event: MouseEvent | TouchEvent, node: Node) => {
      if (node.parentId) return;
      positions.current = { ...positions.current, [node.id]: node.position };
      const state = (stateStore.getState() as Record<string, unknown>) ?? {};
      stateStore.setState({ ...state, positions: positions.current });
    },
    [stateStore]
  );

  return { flowWrapRef, onNodeDragStop };
}
