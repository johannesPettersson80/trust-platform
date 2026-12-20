import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  type Edge,
  type Node,
  ReactFlowProvider,
  useEdgesState,
  useNodesState,
  useReactFlow,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";
import "../../webview/theme.css";
import { buildGraph } from "./layout";
import { visibleFaultsForValidationState } from "./faults";
import type { InspectorNode } from "./NodeInspector";
import { useEquipmentConnections } from "./EquipmentConnections";
import { useBrowseSession } from "./useBrowseSession";
import { useSocketDrawerRoutes, useSocketDrawers } from "./useSocketDrawers";
import { useCanvasHostState } from "./useCanvasHostState";
import { useDiscoverActions, useDiscoverPaneLifecycle } from "./useDiscoverPane";
import type { DeviceDraft } from "./discoverPaneModel";
import { applyFilter, filterReport, protocolsInGraph } from "./filter";
import type { CommApplyResponse } from "../../communication/schemaForm";
import type { AddSlotRequest } from "./types";
import { DevicePreview, useDeviceSearch } from "./DevicePreview";
import { CanvasToolbar } from "./CanvasToolbar";
import { CanvasGraphShell } from "./CanvasGraphShell";
import { useFormRequests } from "./formRequests";
import {
  activeDrawerWidth,
  CanvasDrawerRouter,
  type CanvasDrawerRoutes,
} from "./CanvasDrawerRouter";
import { useCanvasViewport } from "./useCanvasViewport";
import {
  createPlantDraft,
  plantDraftCancelTarget,
  PLANT_DRAG_MIME,
  plantDropPresentation,
  projectPlantDraft,
  resolvePlantDrop,
  type PlantDraft,
} from "../plant/addFlow";
import type { PlantSignalCatalog } from "../plant/signalCatalog";
import { controlStudioHandoff, plantEditDraftForNode } from "../plant/editDraftFromNode";
import { receivePlantEditResult, type PlantEditorTables } from "../plant/editorSession";

interface VsCodeApi {
  postMessage(msg: unknown): void;
  getState(): unknown;
  setState(state: unknown): void;
}

interface PlantSaveConflict {
  currentRevision: string;
  currentPlant: Record<string, unknown> | null;
}
declare function acquireVsCodeApi(): VsCodeApi;

const vscode: VsCodeApi =
  typeof acquireVsCodeApi === "function"
    ? acquireVsCodeApi()
    : { postMessage() {}, getState: () => undefined, setState() {} };

function Canvas() {
  const post = useCallback((message: unknown) => vscode.postMessage(message), []);
  const formRequests = useFormRequests(post);
  const search = useDeviceSearch(post);
  const equipment = useEquipmentConnections(post);
  const {
    open: discoverOpen,
    show: openDiscoverPane,
    close: closeDiscoverPane,
    scanning: discoverScanning,
    progress: discoverProgress,
    results: discoverResults,
    error: discoverError,
    prepareReady: prepareDiscoveryReady,
    handleMessage: handleDiscoveryMessage,
    startScan: onDiscoverScan,
  } = useDiscoverPaneLifecycle(post);
  const [nodes, setNodes, onNodesChange] = useNodesState<Node>([]);
  const [edges, setEdges, onEdgesChange] = useEdgesState<Edge>([]);
  const [editMode, setEditMode] = useState(false);
  const [addSlot, setAddSlot] = useState<
    | {
        kind: "device" | "setup" | "runtime" | "host";
        targetId?: string;
        computerId?: string;
        computerAddress?: string;
        discovery?: { endpoint: string; name: string };
      }
    | undefined
  >(undefined);
  const [filterOpen, setFilterOpen] = useState(false);
  const [hidden, setHidden] = useState<ReadonlySet<string>>(new Set());
  const [searchDraft, setSearchDraft] = useState("");
  const [draft, setDraft] = useState<DeviceDraft | undefined>(undefined);
  const [plantDraft, setPlantDraft] = useState<PlantDraft | undefined>(undefined);
  const [plantSaving, setPlantSaving] = useState(false);
  const [plantSaveError, setPlantSaveError] = useState<string | undefined>(undefined);
  const [plantSaveConflict, setPlantSaveConflict] = useState<PlantSaveConflict | undefined>(undefined);
  const plantDraftOriginRef = useRef<{ selectedId?: string }>({});
  const plantDragSequence = useRef(0);
  const activePlantDragIdRef = useRef<string | undefined>(undefined);
  const [activePlantDragId, setActivePlantDragId] = useState<string | undefined>(undefined);
  const [plantDropTargetId, setPlantDropTargetId] = useState<string | undefined>(undefined);
  const [plantDropMessage, setPlantDropMessage] = useState<string | undefined>(undefined);
  const [selectedId, setSelectedId] = useState<string | undefined>(undefined);
  const [focusTargetId, setFocusTargetId] = useState<string | undefined>(undefined);
  const [keyboardFocusTargetId, setKeyboardFocusTargetId] = useState<string | undefined>(undefined);
  const clearFocusTarget = useCallback(() => setFocusTargetId(undefined), []);
  const [applyResult, setApplyResult] = useState<CommApplyResponse | undefined>(undefined);
  const applyResultSignature = useMemo(
    () =>
      applyResult
        ? JSON.stringify({
            applied: applyResult.applied,
            lifecycle_effect: applyResult.lifecycle_effect,
            message: applyResult.message,
            field_errors: applyResult.field_errors ?? [],
          })
        : "",
    [applyResult]
  );
  const [applyResultLocallyStale, setApplyResultLocallyStale] = useState(false);
  const [plantSignals, setPlantSignals] = useState<PlantSignalCatalog>({
    status: "compile_error",
    commands: [],
    feedbacks: [],
    error: "Compiled PLC signals are not available yet.",
  });
  const [plantEditorTables, setPlantEditorTables] = useState<PlantEditorTables>();
  const { fitView, screenToFlowPosition, getIntersectingNodes } = useReactFlow();
  const clearApplyResult = useCallback(() => {
    setApplyResult(undefined);
    setApplyResultLocallyStale(false);
    post({ type: "clearApplyResult" });
  }, [post]);
  const {
    panel: browseTags,
    tree: browseTree,
    routeMissing: browseRouteMissing,
    routePlan: browseRoutePlan,
    error: browseError,
    loading: browseLoading,
    adsImportLoading,
    adsImportResult,
    open: openBrowse,
    openNode: onBrowse,
    handleMessage: handleBrowseMessage,
    browseTarget: onBrowseTarget,
    trustCertificate: onTrustCertificate,
    createRoute: onCreateRoute,
    copy: onCopy,
    addTags: onAddTags,
    addAdsTags: onAddAdsTags,
    removeAdsTag: onRemoveAdsTag,
    close: closeBrowse,
  } = useBrowseSession(post, clearApplyResult);
  const onHostFocusNode = useCallback((nodeId: string) => {
    setSelectedId(nodeId);
    setFocusTargetId(nodeId);
  }, []);
  // The simulated plants' messages (specification 47): the compiled signal catalog rides on
  // `meta`, and a save or removal answers the panel that asked for it.
  const handlePlantMessage = useCallback((message: unknown) => {
    const msg = message as Record<string, unknown> | null | undefined;
    if (!msg) {
      return false;
    }
    if (receivePlantEditResult(msg)) {
      return true;
    }
    if (msg.type === "meta") {
      if (msg.plantSignals) setPlantSignals(msg.plantSignals as PlantSignalCatalog);
      if (msg.plantEditor) setPlantEditorTables(msg.plantEditor as PlantEditorTables);
      return false;
    }
    if (msg.type === "plantSaveResult") {
      setPlantSaving(false);
      if (msg.ok === true && typeof msg.nodeId === "string") {
        setPlantDraft(undefined);
        setPlantSaveError(undefined);
        setPlantSaveConflict(undefined);
        setSelectedId(msg.nodeId);
        setFocusTargetId(msg.nodeId);
        plantDraftOriginRef.current = {};
      } else {
        setPlantSaveError(typeof msg.message === "string" ? msg.message : "The simulated plant was not saved.");
        setPlantSaveConflict(
          msg.code === "revision_conflict" && typeof msg.currentRevision === "string"
            ? {
                currentRevision: msg.currentRevision,
                currentPlant:
                  msg.currentPlant && typeof msg.currentPlant === "object" && !Array.isArray(msg.currentPlant)
                    ? msg.currentPlant as Record<string, unknown>
                    : null,
              }
            : undefined
        );
      }
      return true;
    }
    if (msg.type === "plantRemoveResult") {
      setPlantSaving(false);
      if (msg.ok === true && typeof msg.runtimeId === "string") {
        setPlantDraft(undefined);
        setPlantSaveError(undefined);
        setPlantSaveConflict(undefined);
        setSelectedId(msg.runtimeId);
        setFocusTargetId(msg.runtimeId);
        setKeyboardFocusTargetId(msg.runtimeId);
        plantDraftOriginRef.current = {};
      } else {
        setPlantSaveError(
          typeof msg.message === "string" ? msg.message : "The simulated plant was not removed."
        );
      }
      return true;
    }
    return false;
  }, []);
  // A socket block's traffic and diagnosis drawers (specification 25 §5.13).
  const socketDrawers = useSocketDrawers(post);
  const handleSocketMessage = socketDrawers.handleMessage;
  const handleFeatureMessage = useCallback(
    (message: unknown) => handlePlantMessage(message) || handleSocketMessage(message),
    [handlePlantMessage, handleSocketMessage],
  );
  const { graph, discoveredAds } = useCanvasHostState({
    handleDiscoveryMessage,
    handleBrowseMessage,
    handleMessage: handleFeatureMessage,
    prepareDiscoveryReady,
    onFocusNode: onHostFocusNode,
    onApplyResult: setApplyResult,
  });

  // Bind both the banner and inspector clicks to the graph React actually drew.
  const postFromGraph = useCallback((message: unknown) => {
    const type = (message as { type?: string } | null)?.type;
    formRequests.post(type === "action" || type === "runtimeConnect" || type === "runtimeDisconnect" || type === "runtimeController"
      ? { ...(message as object), controlRevision: graph.controlRevision }
      : message);
  }, [formRequests.post, graph.controlRevision]);

  const focusNode = useCallback(
    (nodeId: string) => {
      post({ type: "focus", nodeId });
      setFocusTargetId(nodeId);
    },
    [post]
  );

  // §6.1: drop a palette item onto a runtime → that runtime owns the new endpoint.
  const runtimeAt = useCallback(
    (clientX: number, clientY: number) => {
      const pos = screenToFlowPosition({ x: clientX, y: clientY });
      return getIntersectingNodes({ x: pos.x, y: pos.y, width: 1, height: 1 }).find(
        (node) => node.type === "runtime"
      );
    },
    [screenToFlowPosition, getIntersectingNodes]
  );

  const onDragOver = useCallback(
    (e: React.DragEvent) => {
      e.preventDefault();
      if (e.dataTransfer.types.includes(PLANT_DRAG_MIME)) {
        const runtime = runtimeAt(e.clientX, e.clientY);
        setPlantDropTargetId(runtime?.id);
        setPlantDropMessage(undefined);
        e.dataTransfer.dropEffect =
          runtime &&
          (runtime.data as { plantSimulationSupported?: boolean }).plantSimulationSupported === true
            ? "copy"
            : "none";
        return;
      }
      e.dataTransfer.dropEffect = "copy";
    },
    [runtimeAt]
  );

  const onDrop = useCallback(
    (e: React.DragEvent) => {
      e.preventDefault();
      if (e.dataTransfer.types.includes(PLANT_DRAG_MIME)) {
        const runtime = runtimeAt(e.clientX, e.clientY);
        const result = resolvePlantDrop({
          raw: e.dataTransfer.getData(PLANT_DRAG_MIME),
          activeDragSessionId: activePlantDragIdRef.current ?? "",
          targetRuntimeId: runtime?.id,
          eligibleRuntimeIds:
            runtime &&
            (runtime.data as { plantSimulationSupported?: boolean }).plantSimulationSupported === true
              ? [runtime.id]
              : [],
        });
        activePlantDragIdRef.current = undefined;
        setActivePlantDragId(undefined);
        setPlantDropTargetId(undefined);
        if (!result.ok) {
          setPlantDropMessage(result.message);
          return;
        }
        const target = runtime;
        const next = createPlantDraft({
          id: result.runtimeId,
          name: String((target?.data as { label?: string } | undefined)?.label ?? "runtime"),
        });
        clearApplyResult();
        setDraft(undefined);
        setPlantDraft(next);
        setSelectedId(next.id);
        setFocusTargetId(next.id);
        setAddSlot(undefined);
        setPlantDropMessage(undefined);
        return;
      }
      const protocol = e.dataTransfer.getData("application/trust-protocol");
      if (!protocol) {
        return;
      }
      const runtime = runtimeAt(e.clientX, e.clientY);
      const owner = runtime && graph.addOptions?.[runtime.id];
      if (!runtime || !owner?.menu) {
        return; // only runtimes own endpoints (§6.1 drop target decides ownership)
      }
      clearApplyResult();
      setSelectedId(undefined); // add-flow and read-only inspector are mutually exclusive
      setDraft({
        runtimeId: runtime.id,
        runtimeName: owner.destination,
        protocol,
      });
    },
    [runtimeAt, clearApplyResult, graph.addOptions]
  );

  // Context menus and Edit use the very same destination, with no default protocol.
  const onNodeContextMenu = (event: React.MouseEvent, node: Node) => {
    if (node.type !== "runtime" || !graph.addOptions?.[node.id]?.menu) return;
    event.preventDefault();
    editModeValue.onPickSlot({ add: "device", targetId: node.id });
  };

  useEffect(() => {
    setApplyResultLocallyStale(false);
  }, [applyResultSignature]);

  const protocols = useMemo(() => protocolsInGraph(graph), [graph]);
  const report = useMemo(() => filterReport(graph, hidden), [graph, hidden]);
  const editSlotsVisible =
    editMode && !draft && !plantDraft && !selectedId && !browseTags && !discoverOpen && !addSlot && !filterOpen;
  const built = useMemo(
    () => {
      const filtered = applyFilter(graph, hidden);
      const next = buildGraph(
        plantDraft && !plantDraft.persisted ? projectPlantDraft(filtered, plantDraft) : filtered,
        draft ? { runtimeId: draft.runtimeId, protocol: draft.protocol } : undefined,
        editSlotsVisible
      );
      const withDrop = !activePlantDragId
        ? next
        : {
        ...next,
        nodes: next.nodes.map((node) => {
          if (node.type !== "runtime") {
            return node;
          }
          const presentation = plantDropPresentation({
            runtimeId: node.id,
            eligible:
              (node.data as { plantSimulationSupported?: boolean }).plantSimulationSupported === true,
            activeTargetRuntimeId: plantDropTargetId,
          });
          return {
            ...node,
            data: {
              ...node.data,
              plantDropState: presentation.state,
              plantDropLabel: presentation.label,
            },
          };
        }),
      };
      return {
        ...withDrop,
        nodes: withDrop.nodes.map((node) => ({
          ...node,
          selected: node.id === selectedId,
        })),
      };
    },
    [graph, hidden, draft, plantDraft, editSlotsVisible, activePlantDragId, plantDropTargetId, selectedId]
  );

  useEffect(() => {
    if (!activePlantDragId) {
      return;
    }
    const cancelPlantDrag = (event: KeyboardEvent) => {
      if (event.key !== "Escape") {
        return;
      }
      activePlantDragIdRef.current = undefined;
      setActivePlantDragId(undefined);
      setPlantDropTargetId(undefined);
      setPlantDropMessage(undefined);
    };
    window.addEventListener("keydown", cancelPlantDrag);
    return () => window.removeEventListener("keydown", cancelPlantDrag);
  }, [activePlantDragId]);

  useEffect(() => {
    if (!keyboardFocusTargetId || plantDraft) {
      return;
    }
    const focusTarget = () => {
      const node = Array.from(
        document.querySelectorAll<HTMLElement>(".react-flow__node")
      ).find((candidate) => candidate.getAttribute("data-id") === keyboardFocusTargetId);
      const target = node ?? document.querySelector<HTMLElement>("[data-search-devices]");
      if (target) {
        target.focus();
        setKeyboardFocusTargetId(undefined);
      }
    };
    // The draft removal changes the React Flow node set. Focus only after that
    // projection has committed so it is not lost with the discarded draft DOM.
    const retry = window.setTimeout(focusTarget, 180);
    return () => {
      window.clearTimeout(retry);
    };
  }, [keyboardFocusTargetId, plantDraft, nodes]);


  // Resolve the selected node from the freshly-built graph so the inspector reflects
  // live polls and auto-closes if the node is filtered out / disappears (vs a stale snapshot).
  const selectedNode = useMemo<InspectorNode | undefined>(() => {
    if (!selectedId) {
      return undefined;
    }
    const n = built.nodes.find((node) => node.id === selectedId);
    if (!n) return undefined;
    const parents: string[] = [];
    let cursor = n;
    while (cursor.parentId) {
      const current = built.nodes.find((node) => node.id === cursor.parentId);
      if (!current) break;
      parents.unshift(String(current.data.label ?? current.id));
      cursor = current;
    }
    return { id: n.id, type: n.type, data: n.data, owner: parents.join(" › ") };
  }, [selectedId, built.nodes]);
  const socketDrawerRoutes = useSocketDrawerRoutes(socketDrawers, selectedNode?.id);
  const showToolbarTask = () => {
    closeBrowse();
    equipment.setVisible(false);
    setAddSlot(undefined);
    setSelectedId(undefined);
    setDraft(undefined);
    clearApplyResult();
  };
  const toggleHidden = useCallback((protocol: string) => {
    setHidden((prev) => {
      const next = new Set(prev);
      if (next.has(protocol)) {
        next.delete(protocol);
      } else {
        next.add(protocol);
      }
      return next;
    });
  }, []);
  const showAllProtocols = useCallback(() => setHidden(new Set()), []);

  useEffect(() => {
    setSearchDraft(graph.searchQuery ?? "");
  }, [graph.searchQuery]);

  const onSearch = useCallback(
    (e: React.ChangeEvent<HTMLInputElement>) => {
      setSearchDraft(e.target.value);
      post({ type: "search", query: e.target.value });
    },
    [post]
  );
  const clearSearch = useCallback(() => {
    setSearchDraft("");
    post({ type: "search", query: "" });
  }, [post]);

  const {
    origins: discoverOrigins,
    add: onDiscoverAdd,
    open: openDiscoveredDevice,
    isOnCanvas: isDiscoveredDeviceOnCanvas,
    disabledReason: discoveredDisabledReason,
    adopt: onDiscoverAdopt,
  } = useDiscoverActions({
    nodes: built.nodes,
    discoveredAds,
    post,
    openBrowse,
    clearApplyResult,
    close: closeDiscoverPane,
    setSelectedId,
    setDraft,
    setEditMode,
  });
  const sourceId = browseTags?.source?.connection;
  const browseRuntimeId = sourceId
    ? built.nodes.find((node) => node.id === sourceId)?.parentId
    : browseTags?.source?.runtimeId;
  const browseOwner = browseRuntimeId ? graph.addOptions?.[browseRuntimeId] : undefined;
  useEffect(() => {
    if (sourceId && !browseOwner?.connections[sourceId]) closeBrowse();
  }, [sourceId, browseOwner, closeBrowse]);
  const onEditBrowseCredentials = useCallback(() => {
    if (!browseTags || !browseRuntimeId || !browseOwner) {
      return;
    }
    clearApplyResult();
    closeBrowse();
    setSelectedId(undefined);
    setDraft({
      runtimeId: browseRuntimeId,
      runtimeName: browseOwner.destination,
      protocol: browseTags.protocol,
      prefillParams: browseTags.target,
    });
  }, [browseTags, clearApplyResult, closeBrowse, browseRuntimeId, browseOwner]);

  const visibleFaults = visibleFaultsForValidationState(
    graph.faults,
    applyResultLocallyStale
  );
  const fault = visibleFaults[0];
  const editModeValue = useMemo(
    () => ({
      editMode,
      onPickSlot: (slot: AddSlotRequest) => {
        setFilterOpen(false);
        closeDiscoverPane();
        equipment.setVisible(false);
        closeBrowse();
        if (slot.add === "device") {
          plantDraftOriginRef.current = { selectedId };
        }
        setSelectedId(undefined);
        setDraft(undefined);
        clearApplyResult();
        if (slot.add === "device") {
          setAddSlot({ kind: "device", targetId: slot.targetId });
        } else if (slot.add === "runtime") {
          setAddSlot({ kind: "runtime", targetId: slot.targetId, computerId: slot.computerId });
        } else if (slot.add === "setup") {
          setAddSlot({ kind: "setup" });
        } else if (slot.add === "browse") {
          const endpoint = built.nodes.find((node) => node.id === slot.targetId);
          if (endpoint) onBrowse(endpoint);
        }
      },
    }),
    [editMode, clearApplyResult, selectedId, closeDiscoverPane, closeBrowse, equipment.setVisible, built.nodes, onBrowse]
  );

  const drawerRoutes: CanvasDrawerRoutes = { ...socketDrawerRoutes };
  if (equipment.visible && equipment.state) {
    drawerRoutes.equipment = {
      state: equipment.state,
      post,
      onClose: equipment.close,
      onBrowse: () => equipment.setVisible(false),
    };
  }
  const options = addSlot?.targetId ? graph.addOptions?.[addSlot.targetId] : undefined;
  // Match the exact frame that exposed this slot across topology refreshes.
  const slotHost = addSlot?.kind === "runtime"
    ? graph.hosts.find(host => host.id === addSlot.targetId && host.computerId === addSlot.computerId)
    : undefined;
  useEffect(() => {
    if (addSlot?.kind === "device" && !options?.menu) setAddSlot(undefined);
    if (addSlot?.kind === "runtime" && !slotHost) setAddSlot(undefined);
  }, [addSlot, options, slotHost]);
  if (addSlot?.kind === "device" && addSlot.targetId && options?.menu) {
    drawerRoutes.addConnection = {
      groups: options.groups,
      target: { id: addSlot.targetId, name: options.destination },
      plantOption: { eligible: options.plant },
      onBeginPlantDrag: () => {
        const id = `plant-drag-${++plantDragSequence.current}`;
        activePlantDragIdRef.current = id;
        setActivePlantDragId(id);
        setPlantDropTargetId(undefined);
        setPlantDropMessage(undefined);
        return id;
      },
      onEndPlantDrag: () => {
        activePlantDragIdRef.current = undefined;
        setActivePlantDragId(undefined);
        setPlantDropTargetId(undefined);
      },
      onChoosePlant: () => {
        const next = createPlantDraft({
          id: addSlot.targetId ?? "",
          name: options.destination,
        });
        clearApplyResult();
        setDraft(undefined);
        setPlantDraft(next);
        setSelectedId(next.id);
        setFocusTargetId(next.id);
        setAddSlot(undefined);
      },
      onChoose: (protocol) => {
        clearApplyResult();
        setSelectedId(undefined);
        setDraft({
          runtimeId: addSlot.targetId ?? "",
          runtimeName: options.destination,
          protocol,
        });
        setAddSlot(undefined);
      },
      onClose: () => {
        clearApplyResult();
        setAddSlot(undefined);
      },
    };
  }
  if (addSlot?.kind === "setup") {
    drawerRoutes.setupRuntime = {
      onConnect: () => setAddSlot({ kind: "host" }),
      onInstall: () => {
        setAddSlot(undefined);
        post({ type: "addComputer" });
      },
      onChip: () => {
        setAddSlot(undefined);
        post({ type: "installChip" });
      },
      onClose: () => setAddSlot(undefined),
    };
  }
  if (slotHost?.computerId) {
    const { computerId, computerAddress, hostname } = slotHost;
    drawerRoutes.setupRuntime = {
      host: hostname,
      onConnect: () => setAddSlot({ kind: "host", computerId, computerAddress }),
      onInstall: () => {
        setAddSlot(undefined);
        setEditMode(false);
        post({ type: "installHostRuntime", computerId });
      },
      onClose: () => setAddSlot(undefined),
    };
  }
  if (slotHost?.localSetup) {
    drawerRoutes.addRuntime = {
      post,
      onClose: () => {
        clearApplyResult();
        setAddSlot(undefined);
      },
    };
  }
  if (addSlot?.kind === "host") {
    drawerRoutes.addHost = {
      post,
      computerId: addSlot.computerId,
      computerAddress: addSlot.computerAddress,
      discovery: addSlot.discovery,
      onSaved: () => setEditMode(false),
      onClose: () => {
        clearApplyResult();
        setAddSlot(undefined);
      },
    };
  }
  if (filterOpen) {
    drawerRoutes.filter = { protocols, hidden, report, onToggle: toggleHidden, onShowAll: showAllProtocols };
  }
  if (discoverOpen) {
    drawerRoutes.discover = {
      origins: discoverOrigins,
      protocolsByOrigin: graph.discoveryProtocols ?? {},
      scanning: discoverScanning,
      progress: discoverProgress,
      results: discoverResults,
      error: discoverError,
      onScan: onDiscoverScan,
      onAdd: onDiscoverAdd,
      isOnCanvas: isDiscoveredDeviceOnCanvas,
      disabledReason: discoveredDisabledReason,
      onAdopt: onDiscoverAdopt,
      onOpenAdsPortSettings: () => post({ type: "openAdsDiscoverySettings" }),
      onClose: closeDiscoverPane,
    };
  }
  if (draft) {
    const choices = graph.addOptions?.[draft.runtimeId];
    const visible = choices?.groups.flatMap((group) => group.entries.map((entry) => entry.protocol));
    const catalog = choices?.menu ? choices.schema : undefined;
    drawerRoutes.addDevice = {
      schema: catalog && { ...catalog, protocols: catalog.protocols.filter(p => visible?.includes(p.id)) },
      applyResult,
      reachable: choices?.reachable === true,
      canSave: choices?.can_save === true,
      setupMessage: graph.editUnavailable?.[draft.runtimeId],
      target: { id: draft.runtimeId, name: draft.runtimeName },
      preselectProtocol: draft.protocol,
      preselectParams: draft.prefillParams,
      post: formRequests.post,
      busy: formRequests.busy,
      onValidationStale: () => setApplyResultLocallyStale(true),
      onSaved: (nodeId) => {
        setDraft(undefined);
        if (nodeId) {
          setSelectedId(nodeId);
          setFocusTargetId(nodeId);
          post({ type: "selectNode", nodeId });
        }
      },
      onClose: () => {
        clearApplyResult();
        setDraft(undefined);
      },
    };
  }
  if (plantDraft) {
    drawerRoutes.plantDraft = {
      draft: plantDraft,
      signalCatalog: plantSignals,
      tables: plantEditorTables,
      post,
      onChange: (next) => {
        setPlantSaveError(undefined);
        setPlantDraft({ ...next, dirty: true });
      },
      // Rust's opened draft: defaults made explicit, not a user change.
      onOpened: (next) => setPlantDraft(next),
      saving: plantSaving,
      saveError: plantSaveError,
      saveConflict: plantSaveConflict,
      onReloadConflict: () => {
        const nodeId = plantDraft.id;
        setPlantDraft(undefined);
        setPlantSaveError(undefined);
        setPlantSaveConflict(undefined);
        setSelectedId(nodeId);
        setFocusTargetId(nodeId);
        setKeyboardFocusTargetId(nodeId);
        post({ type: "selectNode", nodeId });
      },
      onSave: (candidate) => {
        setPlantSaving(true);
        setPlantSaveError(undefined);
        setPlantSaveConflict(undefined);
        post({
          type: "plantSave",
          runtimeId: plantDraft.runtimeId,
          candidate,
          ...(plantDraft.savedConfigurationRevision
            ? { expectedRevision: plantDraft.savedConfigurationRevision }
            : {}),
        });
      },
      onRemove: plantDraft.persisted
        ? () => {
            setPlantSaving(true);
            setPlantSaveError(undefined);
            post({
              type: "plantRemove",
              runtimeId: plantDraft.runtimeId,
              plantId: plantDraft.plantId,
              expectedRevision: plantDraft.savedConfigurationRevision,
            });
          }
        : undefined,
      onOpenControlStudio: withHandoff(controlStudioHandoff(plantDraft), post),
      onCancel: () => {
        const restoreId = plantDraftCancelTarget({
          previousSelectedId: plantDraftOriginRef.current.selectedId,
          runtimeId: plantDraft.runtimeId,
          availableNodeIds: built.nodes
            .filter((node) => node.id !== plantDraft.id)
            .map((node) => node.id),
        });
        setPlantDraft(undefined);
        setSelectedId(restoreId);
        setFocusTargetId(restoreId);
        setKeyboardFocusTargetId(restoreId ?? "__canvas_add__");
        plantDraftOriginRef.current = {};
      },
    };
  }
  if (selectedNode && !draft && !plantDraft && !addSlot && !discoverOpen && !filterOpen && !browseTags) {
    const selectedGraphNode = built.nodes.find((node) => node.id === selectedNode.id);
    const runtime = built.nodes.find((node) => node.id === selectedGraphNode?.parentId);
    const owner = runtime ? graph.addOptions?.[runtime.id] : undefined;
    const plantEditDraft = selectedGraphNode
      ? plantEditDraftForNode(selectedGraphNode, String(runtime?.data.label ?? "runtime"))
      : undefined;
    drawerRoutes.inspectNode = {
      node: selectedNode,
      inspectOwner: runtime && !owner?.schema
        ? () => { setSelectedId(runtime.id); setFocusTargetId(runtime.id); }
        : undefined,
      schema: selectedNode.data.project === true ? owner?.schema : undefined,
      params: selectedNode.data.params as Record<string, unknown> | undefined,
      reachable: owner?.reachable === true,
      canSave: owner?.can_save === true,
      applyResult,
      post: postFromGraph,
      busy: formRequests.busy,
      onFocus: focusNode,
      onBrowse: owner?.connections[selectedNode.id] ? onBrowse : undefined,
      onTraffic: socketDrawers.onTraffic,
      onDiagnose: socketDrawers.onDiagnose,
      onConfigurePlant: plantEditDraft && owner?.plant
        ? () => {
            plantDraftOriginRef.current = { selectedId: selectedNode.id };
            setPlantDraft(plantEditDraft);
          }
        : undefined,
      onOpenControlStudio: plantEditDraft && owner?.plant
        ? withHandoff(controlStudioHandoff(plantEditDraft), post)
        : undefined,
      onClose: () => {
        clearApplyResult();
        setSelectedId(undefined);
      },
    };
  }
  const browseLabel = [browseOwner?.destination, browseTags?.label].filter(Boolean).join(" › ");
  if (browseTags?.protocol === "ads") {
    // An ADS PLC's tags are picked per AMS port (main 3abbbb6c3).
    drawerRoutes.adsBrowse = {
      targetLabel: browseLabel,
      target: browseTags.target,
      tree: browseTree,
      routeMissing: browseRouteMissing,
      routePlan: browseRoutePlan,
      error: browseError,
      loading: browseLoading,
      importLoading: adsImportLoading,
      importResult: adsImportResult,
      onCreateRoute,
      onCopy,
      onBrowseTarget,
      onAddTags: onAddAdsTags,
      onRemoveTag: onRemoveAdsTag,
      onClose: closeBrowse,
      post,
    };
  } else if (browseTags) {
    drawerRoutes.browseTags = {
      title: browseTags.title,
      actionLabel: browseTags.actionLabel,
      targetLabel: browseLabel,
      protocol: browseTags.protocol,
      target: browseTags.target,
      tree: browseTree,
      routeMissing: browseRouteMissing,
      routePlan: browseRoutePlan,
      error: browseError,
      loading: browseLoading,
      onCreateRoute,
      onTrustCertificate,
      onEditCredentials: onEditBrowseCredentials,
      onCopy,
      onBrowseTarget,
      onAddTags,
      onClose: closeBrowse,
      post,
    };
  }

  // Reserving the active drawer's own width keeps the graph beside the task
  // surface instead of underneath it, including when routes swap widths.
  const activeDrawerW = activeDrawerWidth(drawerRoutes);
  const drawerOpen = activeDrawerW > 0;
  const { flowWrapRef, onNodeDragStop } = useCanvasViewport({
    nodes,
    nextNodes: built.nodes,
    nextEdges: built.edges,
    setNodes,
    setEdges,
    fitView,
    hasBanner: Boolean(graph.banner),
    focusTargetId,
    clearFocusTarget,
    editMode,
    activeDrawerWidth: activeDrawerW,
    discoveryOpen: discoverOpen,
    discoveryResultCount: discoverResults.length,
    discoveryProgressCount: discoverProgress.length,
    discoveryScanning: discoverScanning,
    browseOpen: Boolean(browseTags),
    browseTreeSize: browseTree?.length ?? 0,
    browseLoading,
    applyResultSignature,
    builtNodeCount: built.nodes.length,
    stateStore: vscode,
  });

  const fieldIssueCount = applyResultLocallyStale ? 0 : applyResult?.field_errors?.length ?? 0;
  const fieldIssueLabel =
    fieldIssueCount > 0
      ? `${fieldIssueCount} field issue${fieldIssueCount === 1 ? "" : "s"} · fix highlighted fields`
      : undefined;
  const fieldIssueTitle =
    fieldIssueCount > 0
      ? applyResult?.message || "Fix the highlighted fields and try again."
      : undefined;
  return (
    <div style={{ position: "absolute", inset: 0, display: "flex", flexDirection: "column" }}>
      {equipment.state && !equipment.visible ? (
        <button
          className="trust-button"
          style={{ alignSelf: "flex-start", margin: 6 }}
          onClick={() => equipment.setVisible(true)}
        >
          Connections for {equipment.state.instance}
        </button>
      ) : null}
      <CanvasToolbar
        searchDraft={searchDraft}
        onSearch={onSearch}
        onClearSearch={clearSearch}
        fieldIssueLabel={fieldIssueLabel}
        fieldIssueTitle={fieldIssueTitle}
        fault={fault}
        visibleFaultCount={visibleFaults.length}
        onFocusFault={focusNode}
        filterOpen={filterOpen}
        onToggleFilter={() => {
          showToolbarTask();
          setFilterOpen((value) => !value);
          closeDiscoverPane();
        }}
        searching={search.preview?.running === true}
        onSearchDevices={() => {
          showToolbarTask();
          closeDiscoverPane();
          setEditMode(false);
          setFilterOpen(false);
          search.start();
        }}
        editMode={editMode}
        onToggleEdit={() => {
          search.dismiss();
          showToolbarTask();
          closeDiscoverPane();
          setEditMode((value) => !value);
          setFilterOpen(false);
        }}
      />

      {search.preview && <DevicePreview
        preview={search.preview}
        onDismiss={search.dismiss}
        onAdvanced={() => {
          showToolbarTask();
          search.dismiss();
          setFilterOpen(false);
          openDiscoverPane();
        }}
        onChoose={(choice, name) => {
          showToolbarTask();
          setFilterOpen(false);
          if (choice.kind === "computer") {
            post({ type: "addComputer", name, ssh: choice.ssh });
          } else if (choice.kind === "connect") {
            setAddSlot({ kind: "host", discovery: { endpoint: choice.endpoint, name } });
          } else {
            const owner = graph.addOptions?.[choice.runtimeId];
            if (owner) openDiscoveredDevice({
              runtimeId: choice.runtimeId, runtimeName: owner.destination,
              protocol: choice.candidate.protocol, prefillParams: choice.candidate.params,
            }, choice.candidate.label);
          }
        }}
      />}

      <div style={{ position: "relative", flex: 1, minHeight: 0, display: "flex", flexDirection: "row" }}>
        <CanvasGraphShell
          flowWrapRef={flowWrapRef}
          nodes={nodes}
          edges={edges}
          onNodesChange={onNodesChange}
          onEdgesChange={onEdgesChange}
          onNodeDragStop={onNodeDragStop}
          onDrop={onDrop}
          onDragOver={onDragOver}
          plantDropMessage={plantDropMessage}
          onNodeContextMenu={onNodeContextMenu}
          editMode={editModeValue}
          graph={graph}
          post={postFromGraph}
          onSelectNode={(node) => {
            closeBrowse();
            closeDiscoverPane();
            setFilterOpen(false);
            setAddSlot(undefined);
            equipment.setVisible(false);
            clearApplyResult();
            setDraft(undefined); // selection and the add-flow share the right drawer
            // A saved plant opens in the shared inspector like every runtime child; its Configure
            // plant opens the setup editor (specification 47 §5, §6.1).
            setSelectedId(node.id);
            setFocusTargetId(node.id);
            post({ type: "selectNode", nodeId: node.id });
          }}
        />

        {/* Reserves the active drawer's width in the flex row so the canvas column narrows by exactly
            that much — the right-anchored panel lands in this gap and never covers a node. */}
        {drawerOpen && <div aria-hidden="true" style={{ width: activeDrawerW, flexShrink: 0 }} />}

        <CanvasDrawerRouter routes={drawerRoutes} />
      </div>
    </div>
  );
}

/** Sends a handoff when there is one; no action otherwise. */
function withHandoff(
  handoff: Record<string, unknown> | undefined,
  post: (message: unknown) => void,
): (() => void) | undefined {
  return handoff ? () => post(handoff) : undefined;
}

export function NetworkCanvasApp() {
  return (
    <ReactFlowProvider>
      <Canvas />
    </ReactFlowProvider>
  );
}
