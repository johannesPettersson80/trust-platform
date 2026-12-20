#!/usr/bin/env node
// Render gate for the React Flow Network Canvas: renders the built webview bundle in headless
// Chromium across several fixtures (incl. Edit mode and a dense fleet), measures every
// `.react-flow__node` rect, and FAILS if any two nodes PARTIALLY overlap (parent⊃child nesting is
// fine; partial overlap is a bug). It also locks visible status semantics that cannot be proved by
// the pure graph model alone. Replaces the deleted HTML-view gate. Catches both layout-math and
// render/position-merge overlaps (e.g. the 2026-06-18 edit-mode SCADA overlap).
//
// Skips gracefully (exit 0) when no Chromium is available, so CI without a browser doesn't fail;
// it gates wherever Chromium is present (dev machines, browser-equipped CI).
const { runBrowser } = require("./browser-command.js");
const fs = require("fs");
const os = require("os");
const path = require("path");
const { pathToFileURL } = require("url");

const ROOT = path.resolve(__dirname, "..");
const BUNDLE = path.join(ROOT, "media", "networkCanvasWebview.js");
const CSS = path.join(ROOT, "media", "networkCanvasWebview.css");

function findChrome() {
  const selected = process.env.CHROME || process.env.CHROMIUM;
  const cands = selected ? [selected] : [
    "chromium",
    "chromium-browser",
    "google-chrome",
    "google-chrome-stable",
  ];
  for (const c of cands) {
    try {
      const version = runBrowser("probe", c, ["--version"]).trim();
      console.error(`[canvas-geometry] browser=${c} version=${version}`);
      return c;
    } catch {
      /* try next */
    }
  }
  return null;
}

// A runtime with `n` endpoints (protocol-cycled), used to build fixtures.
function rt(id, name, protocols) {
  return {
    id,
    name,
    mode: "online",
    health: "connected",
    detail: "ok",
    endpoints: protocols.map((p, i) => ({
      id: `${id}-ep${i}`,
      kind: p === "opcua" || p === "mqtt" ? "service" : p === "mesh" ? "peer" : "field",
      protocol: p,
      name: `${p} ${i}`,
      role: p === "opcua" ? "server" : p === "ethercat" ? "master" : "client",
      health: "connected",
      detail: "ok",
      // §10.2: EtherCAT segments carry slave children → taller node; gate must stay overlap-free.
      children:
        p === "ethercat"
          ? [
              { id: `${id}-ep${i}-s0`, kind: "field_slave", slot: 0, name: "EK1100 (slot 0)", model: "EK1100", channels: 1, source: "config", health: "configured_policy" },
              { id: `${id}-ep${i}-s1`, kind: "field_slave", slot: 1, name: "EL1008 (slot 1)", model: "EL1008", channels: 8, source: "config", health: "configured_policy" },
              { id: `${id}-ep${i}-s2`, kind: "field_slave", slot: 2, name: "EL2008 (slot 2)", model: "EL2008", channels: 8, source: "config", health: "configured_policy" },
            ]
          : undefined,
    })),
  };
}

// Contextual menus in the order supplied by devicesTopology (§5.14).
const GROUPS = [
  { label: "Devices and I/O", advanced: false, entries: [
    { protocol: "modbus_tcp", title: "Modbus TCP", badge: "MB", purpose: "Connect a meter." },
  ] },
  { label: "Advanced integrations", advanced: true, entries: [
    { protocol: "mesh", title: "Mesh / Zenoh", badge: "MESH", purpose: "Configure a peer network." },
  ] },
];

const FIXTURES = [
  {
    name: "single (view)",
    edit: false,
    nc: {
      kind: "graph",
      title: "NC",
      summary: "",
      hosts: [{ id: "h1", localSetup: true, hostname: "pi-1", label: "pi", health: "connected", reachabilityWord: "Reachable", containers: [], runtimes: [rt("rt1", "Line A", ["modbus_tcp", "opcua"])] }],
      links: [{ id: "l1", from: "rt1-ep1", to: "ext-scada", protocol: "opcua", role: "server", status: "connected", proven: true, tone: "ok", secure: true }],
      external: [{ id: "ext-scada", name: "SCADA", kind: "client", label: "SCADA", presents: "OPC UA client" }],
      faults: [],
    },
  },
  {
    name: "single (edit)",
    edit: true,
    menuTarget: "rt1",
    nc: {
      kind: "graph",
      title: "NC",
      summary: "",
      addOptions: {
        rt1: { menu: true, destination: "pi-1 › Line A", groups: GROUPS, plant: true, connections: {} },
      },
      hosts: [{ id: "h1", localSetup: true, hostname: "pi-1", label: "pi", health: "connected", reachabilityWord: "Reachable", containers: [], runtimes: [rt("rt1", "Line A", ["modbus_tcp", "opcua"])] }],
      links: [{ id: "l1", from: "rt1-ep1", to: "ext-scada", protocol: "opcua", role: "server", status: "connected", proven: true, tone: "ok", secure: true }],
      external: [{ id: "ext-scada", name: "SCADA", kind: "client", label: "SCADA", presents: "OPC UA client" }],
      faults: [],
    },
  },
  {
    name: "dense fleet (edit)",
    edit: true,
    menuTarget: "rtA",
    nc: {
      kind: "graph",
      title: "NC",
      summary: "",
      addOptions: {
        rtA: {
          menu: true, destination: "pi-1 › Line A", groups: GROUPS, plant: false,
          connections: { "rtA-ep3": "Add channels" },
        },
      },
      hosts: [
        {
          id: "h1",
          localSetup: true,
          hostname: "pi-1",
          label: "pi",
          health: "connected",
          reachabilityWord: "Reachable",
          containers: [],
          runtimes: [rt("rtA", "Line A", ["modbus_tcp", "opcua", "mqtt", "ethercat", "mesh"])],
        },
        {
          id: "h2",
          hostname: "ipc-2",
          computerId: "saved-2",
          computerAddress: "192.168.77.2",
          controlRoute: { from: "h1", label: "TCP", state: "2 of 3 online", established: false, tone: "warning" },
          label: "ipc",
          health: "degraded",
          reachabilityWord: "Unreachable",
          containers: [{ id: "c1", name: "pkr", image: "trust:0.24", status: "running", runtimes: [rt("rtB", "Packer", ["modbus_tcp", "mesh"]), rt("rtC", "Filler", ["gpio"])] }],
          runtimes: [rt("rtD", "Edge", ["opcua", "mesh"])],
        },
        {
          id: "h3", hostname: "Empty cabinet", label: "192.168.77.3", computerId: "saved-3",
          computerAddress: "192.168.77.3", health: "unknown", reachabilityWord: "No runtime",
          containers: [], runtimes: [],
        },
      ],
      meshBus: {
        id: "bus:mesh", label: "Mesh fabric", draft: false,
        drops: [
          { item: "rtA-ep4", proven: true, tone: "neutral" },
          { item: "rtD-ep1", proven: true, tone: "neutral" },
          { item: "rtB-ep1", proven: true, tone: "neutral" },
        ],
      },
      links: [
        { id: "l1", from: "rtA-ep1", to: "ext-scada", protocol: "opcua", role: "server", status: "connected", proven: true, tone: "ok", secure: true },
        { id: "l2", from: "rtA-ep2", to: "ext-broker", protocol: "mqtt", role: "client", status: "connected", proven: true, tone: "ok", secure: false },
        { id: "l3", from: "rtD-ep0", to: "ext-hist", protocol: "opcua", role: "server", status: "degraded", proven: true, tone: "warning", secure: false },
      ],
      external: [
        { id: "ext-scada", name: "SCADA", kind: "client", label: "SCADA", presents: "OPC UA client" },
        { id: "ext-broker", name: "Broker", kind: "broker", label: "Broker", presents: "MQTT broker" },
        { id: "ext-hist", name: "Historian", kind: "client", label: "Historian", presents: "OPC UA client" },
      ],
      faults: [],
    },
  },
  {
    name: "status truth (view)",
    edit: false,
    renderContractRuntimeId: "runtime:managed-unavailable",
    nc: {
      kind: "graph",
      title: "NC",
      summary: "",
      hosts: [
        {
          id: "host:status-truth",
          localSetup: true,
          hostname: "this-computer",
          label: "This computer",
          health: "connected",
          reachabilityWord: "Reachable",
          containers: [],
          runtimes: [
            {
              id: "runtime:managed-unavailable",
              name: "Managed runtime",
              mode: "managed",
              health: "error",
              lifecycleState: "unavailable",
              detail: "Status unavailable — refresh before starting.",
              // The state word and inspector rows the language server words (trust-devices canvas::fleet).
              stateWord: "Status unavailable",
              summary: [{ label: "State", value: "Status unavailable · Status unavailable — refresh before starting.", wide: false }, { label: "Run target", value: "Not selected", wide: false }, { label: "Mode", value: "Managed", wide: false }, { label: "Address", value: "127.0.0.1:9902", wide: false }, { label: "Connections", value: "7", wide: false }],
              controlEndpoint: "tcp://127.0.0.1:9902",
              managed: true,
              managedName: "cell1",
              // The controls the language server gives the node (trust-devices canvas::fleet).
              controls: [
                { action: "managedStart", label: "Start", kind: "primary", enabled: false },
                { action: "setAsRunTarget", label: "Set as run target", kind: "secondary", enabled: true },
                { action: "openRuntimeLogs", label: "Logs", kind: "secondary", enabled: true },
                { action: "openRuntimeSettings", label: "Settings", kind: "secondary", enabled: true },
              ],
              endpoints: [
                { id: "endpoint:connected", kind: "service", protocol: "opcua", name: "Connected", role: "client", health: "connected", detail: "connected", stateWord: "Connected", draft: false },
                { id: "endpoint:degraded", kind: "service", protocol: "opcua", name: "Degraded", role: "client", health: "degraded", detail: "degraded", stateWord: "Degraded", draft: false },
                { id: "endpoint:error", kind: "service", protocol: "opcua", name: "Error", role: "client", health: "error", detail: "error", stateWord: "Error", draft: false },
                { id: "endpoint:future", kind: "service", protocol: "opcua", name: "Future", role: "client", health: "future_status", detail: "future", stateWord: "Future Status", draft: false },
                { id: "endpoint:configured", kind: "service", protocol: "opcua", name: "Configured", role: "client", health: "configured_policy", detail: "Waiting for runtime restart.", stateWord: "Configured", draft: false },
                { id: "endpoint:disabled", kind: "service", protocol: "opcua", name: "Disabled", role: "client", health: "disabled", detail: "This endpoint is disabled.", stateWord: "Disabled", draft: false },
                { id: "endpoint:mesh", kind: "peer", protocol: "mesh", name: "Mesh / Zenoh", role: "peer", health: "degraded", detail: "Two configured peers.", stateWord: "Degraded", draft: false },
              ],
            },
            {
              id: "runtime:managed-starting",
              name: "Managed alpha",
              mode: "managed",
              health: "pending",
              lifecycleState: "starting",
              detail: "Starting managed local runtime…",
              stateWord: "Starting",
              summary: [{ label: "State", value: "Starting · Starting managed local runtime…", wide: false }, { label: "Run target", value: "Not selected", wide: false }, { label: "Mode", value: "Managed", wide: false }, { label: "Connections", value: "0", wide: false }],
              managed: true,
              managedName: "cell-starting",
              // The controls the language server gives the node (trust-devices canvas::fleet).
              controls: [
                { action: "none", label: "Updating…", kind: "primary", enabled: false },
                { action: "setAsRunTarget", label: "Set as run target", kind: "secondary", enabled: true },
                { action: "openRuntimeLogs", label: "Logs", kind: "secondary", enabled: true },
                { action: "openRuntimeSettings", label: "Settings", kind: "secondary", enabled: true },
              ],
              endpoints: [],
            },
            {
              id: "runtime:managed-stopping",
              name: "Managed beta",
              mode: "managed",
              health: "pending",
              lifecycleState: "stopping",
              detail: "Stopping managed local runtime…",
              stateWord: "Stopping",
              summary: [{ label: "State", value: "Stopping · Stopping managed local runtime…", wide: false }, { label: "Run target", value: "Not selected", wide: false }, { label: "Mode", value: "Managed", wide: false }, { label: "Connections", value: "0", wide: false }],
              managed: true,
              managedName: "cell-stopping",
              // The controls the language server gives the node (trust-devices canvas::fleet).
              controls: [
                { action: "none", label: "Updating…", kind: "primary", enabled: false },
                { action: "setAsRunTarget", label: "Set as run target", kind: "secondary", enabled: true },
                { action: "openRuntimeLogs", label: "Logs", kind: "secondary", enabled: true },
                { action: "openRuntimeSettings", label: "Settings", kind: "secondary", enabled: true },
              ],
              endpoints: [],
            },
            {
              id: "runtime:configured",
              name: "Configured runtime",
              mode: "connect",
              // A configured runtime that does not run rolls up to stopped (trust-devices view::health).
              health: "stopped",
              detail: "Configured in project files; runtime is not running.",
              stateWord: "Stopped",
              summary: [{ label: "State", value: "Stopped · runtime is not running.", wide: false }, { label: "Run target", value: "Not selected", wide: false }, { label: "Mode", value: "Connect", wide: false }, { label: "Connections", value: "0", wide: false }],
              endpoints: [],
            },
          ],
        },
      ],
      meshBus: {
        id: "bus:mesh", label: "Mesh fabric", draft: false,
        drops: [
          { item: "endpoint:mesh", proven: true, tone: "neutral" },
          { item: "external:mesh-degraded", proven: true, tone: "warning", hover_text: "Degraded — Mesh peer latency is elevated." },
          { item: "external:mesh-error", proven: true, tone: "error", hover_text: "Error — Mesh peer authentication failed." },
        ],
      },
      links: [
        { id: "link:connected", from: "endpoint:connected", to: "external:connected", protocol: "opcua", role: "client", status: "connected", proven: true, tone: "ok", secure: false, detail: "Session established.", hoverText: "Connected — Session established." },
        { id: "link:degraded", from: "endpoint:degraded", to: "external:degraded", protocol: "opcua", role: "client", status: "degraded", proven: true, tone: "warning", secure: false, detail: "Peer handshake is retrying.", hoverText: "Degraded — Peer handshake is retrying." },
        { id: "link:error", from: "endpoint:error", to: "external:error", protocol: "opcua", role: "client", status: "error", proven: true, tone: "error", secure: false, detail: "Peer certificate was rejected.", hoverText: "Error — Peer certificate was rejected." },
        { id: "link:future", from: "endpoint:future", to: "external:future", protocol: "opcua", role: "client", status: "future_status", proven: false, tone: "neutral", secure: false, hoverText: "Future Status" },
        { id: "link:configured", from: "endpoint:configured", to: "external:configured", protocol: "opcua", role: "client", status: "configured_policy", proven: false, tone: "neutral", secure: false, detail: "Waiting for runtime restart.", hoverText: "Configured — Waiting for runtime restart." },
        { id: "link:mesh-degraded", from: "endpoint:mesh", to: "external:mesh-degraded", protocol: "mesh", role: "peer", status: "degraded", proven: true, tone: "warning", secure: true, detail: "Mesh peer latency is elevated.", hoverText: "Degraded — Mesh peer latency is elevated." },
        { id: "link:mesh-error", from: "endpoint:mesh", to: "external:mesh-error", protocol: "mesh", role: "peer", status: "error", proven: true, tone: "error", secure: true, detail: "Mesh peer authentication failed.", hoverText: "Error — Mesh peer authentication failed." },
      ],
      external: [
        { id: "external:connected", name: "Connected peer", kind: "server", label: "Connected peer", presents: "OPC UA server" },
        { id: "external:degraded", name: "Degraded peer", kind: "server", label: "Degraded peer", presents: "OPC UA server" },
        { id: "external:error", name: "Error peer", kind: "server", label: "Error peer", presents: "OPC UA server" },
        { id: "external:future", name: "Future peer", kind: "server", label: "Future peer", presents: "OPC UA server" },
        { id: "external:configured", name: "Configured peer", kind: "server", label: "Configured peer", presents: "OPC UA server" },
        { id: "external:mesh-degraded", name: "tcp/192.168.77.11:7447", kind: "peer", label: "tcp/192.168.77.11:7447", presents: "Mesh peer" },
        { id: "external:mesh-error", name: "tcp/192.168.77.12:7447", kind: "peer", label: "tcp/192.168.77.12:7447", presents: "Mesh peer" },
      ],
      faults: [],
    },
  },
];

// Runs inside the page: flag pairs that overlap where NEITHER contains the other, then exercise
// visible status truth against the actual React/SVG DOM for the dedicated contract fixture.
const MEASURE = `
function __finishMeasure(result){
  result.edgeWait=window.__edgeWait||null;
  result.edgesAtEnd=document.querySelectorAll('.react-flow__edge').length;
  var pre=document.createElement('pre');pre.id='nc-geom-result';
  pre.textContent=JSON.stringify(result);
  document.body.appendChild(pre);
}
function __check(result,condition,message){if(!condition)result.renderFailures.push(message);}
function __edgeIsDashed(result,id){
  var edge=document.querySelector('.react-flow__edge[data-id="'+id+'"]');
  var path=edge&&edge.querySelector('.react-flow__edge-path');
  __check(result,Boolean(path),'missing rendered edge '+id);
  if(!path)return undefined;
  var dash=(path.style.strokeDasharray||getComputedStyle(path).strokeDasharray||'').trim();
  return dash!==''&&dash!=='none';
}
function __resolvedColor(value){
  var probe=document.createElement('span');
  probe.style.color=value;document.body.appendChild(probe);
  var color=getComputedStyle(probe).color;probe.remove();return color;
}
function __checkHealthEdge(result,id,status,detail,expectedColor){
  var edge=document.querySelector('.react-flow__edge[data-id="'+id+'"]');
  var path=edge&&edge.querySelector('.react-flow__edge-path');
  __check(result,Boolean(path),'missing rendered edge '+id);
  if(path&&expectedColor){
    __check(result,getComputedStyle(path).stroke===__resolvedColor(expectedColor),id+' must use '+status+' semantic tone');
  }
  var target=edge&&edge.querySelector('[data-link-health]');
  __check(result,Boolean(target),id+' must expose an interactive health-detail target');
  if(!target)return;
  target.dispatchEvent(new MouseEvent('mouseover',{bubbles:true,cancelable:true,view:window}));
  target.focus();
  var label=(target.getAttribute('aria-label')||'').replace(/\\s+/g,' ').trim();
  var title=target.querySelector('title');
  __check(result,label===status+' — '+detail,id+' must expose exact accessible status detail (got "'+label+'")');
  __check(result,Boolean(title)&&(title.textContent||'').trim()===status+' — '+detail,id+' must preserve exact native hover text');
}
function __checkHealthTooltip(result,id,status,detail){
  var tooltip=document.querySelector('[data-link-health-detail="'+id+'"]');
  __check(result,Boolean(tooltip),id+' must show readable status detail on hover or focus');
  if(tooltip){
    __check(result,(tooltip.textContent||'').replace(/\\s+/g,' ').trim()===status+' — '+detail,id+' tooltip text must preserve status detail');
  }
}
const __cells='button[data-runtime-slot],button[data-canvas-add],button[data-connection-add],button[data-workspace-add]';
function __checkCells(result,id){
  var node=function(name){return document.querySelector('.react-flow__node[data-id="'+name+'"]');};
  var cells=Array.from(document.querySelectorAll(__cells));
  __check(result,!document.querySelector('.react-flow__node-host button'),'setup control in a computer header');
  if(!id){
    __check(result,cells.length===0&&!document.querySelector('.react-flow__node-slot'),'normal view contains setup placeholders');
    return;
  }
  var dense=id==='rtA';
  var paths=Array.from(document.querySelectorAll('.react-flow__edge-path,[data-control-path] path'));
  __check(result,paths.length>=(dense?7:1),'program, mesh or control wires missing during Edit');
  __check(result,cells.length===(dense?6:3),'unexpected number of empty cells: '+cells.length);
  function checkCell(selector,ownerId,action,destination,after){
    var button=document.querySelector(selector);
    if(!button){__check(result,false,'missing '+selector);return;}
    var rect=button.getBoundingClientRect();
    var style=getComputedStyle(button);
    var title=button.title;
    __check(result,title.includes(action)&&title.includes(destination)&&button.getAttribute('aria-label')===title,
      selector+' needs an accessible action and destination');
    __check(result,button.textContent.trim()==='+'&&style.borderTopStyle==='dashed'&&
      style.visibility==='visible'&&rect.width>0&&rect.height>0,selector+' must be a visible dashed plus cell');
    __check(result,button.scrollWidth<=button.clientWidth+1&&button.scrollHeight<=button.clientHeight+1,selector+' clips its plus');
    if(ownerId){
      var owner=node(ownerId);
      if(!owner){__check(result,false,'missing owner '+ownerId);return;}
      var parent=owner.getBoundingClientRect();
      var margin=owner.classList.contains('react-flow__node-endpoint')?0:56*parent.width/owner.offsetWidth;
      __check(result,rect.left>parent.left&&rect.top>=parent.top+margin&&rect.right<parent.right&&rect.bottom<parent.bottom,
        selector+' crosses its owner frame or header');
    }
    if(after){
      var sibling=node(after);
      __check(result,sibling&&sibling.getBoundingClientRect().right<rect.left,selector+' must follow '+after);
    }
    for(var path of paths){
      var transform=path.getScreenCTM();
      if(!transform)continue;
      for(var d=0,len=path.getTotalLength();d<=len;d+=2){
        var p=path.getPointAtLength(d).matrixTransform(transform);
        if(p.x>=rect.left&&p.x<=rect.right&&p.y>=rect.top&&p.y<=rect.bottom){
          __check(result,false,selector+' overlaps a wire at '+Math.round(p.x)+','+Math.round(p.y));
          break;
        }
      }
    }
  }
  checkCell('[data-runtime-slot="h1"]','h1','Add runtime','pi-1',id);
  checkCell('[data-canvas-add="'+id+'"]',id,'Add connection','Line A',id+'-ep1');
  checkCell('[data-workspace-add]',null,'Add device','Workspace',dense?'h3':'h1');
  if(dense){
    checkCell('[data-runtime-slot="h2"]','h2','Add runtime','ipc-2','c1');
    checkCell('[data-runtime-slot="h3"]','h3','Add runtime','Empty cabinet');
    checkCell('[data-connection-add="rtA-ep3"]','rtA-ep3','Add channels','ethercat 3');
  }
}
async function __checkMenus(result,id){
  var settle=function(){return new Promise(function(done){setTimeout(done,180);});};
  async function open(selector,drawerSelector){
    var control=document.querySelector(selector);
    if(control)control.click();
    await settle();
    var drawer=document.querySelector(drawerSelector);
    __check(result,drawer&&!document.querySelector(__cells),selector+' did not open its own drawer');
    return drawer;
  }
  async function close(drawer){
    var button=drawer&&drawer.querySelector('button[aria-label="Close"]');
    if(button)button.click();
    await settle();
    __check(result,button&&document.querySelector('[data-runtime-slot="h1"]'),'Cancel should restore Edit');
  }
  var local=await open('[data-runtime-slot="h1"]','aside[aria-label="Add a runtime"]');
  __check(result,local&&local.querySelector('#local-runtime-name'),'local slot must start local creation');
  await close(local);
  if(id==='rtA'){
    var host=await open('[data-runtime-slot="h2"]','aside[aria-label="Add runtime"]');
    var actions=host&&Array.from(host.querySelectorAll('[data-host-action]'),b=>b.dataset.hostAction).sort();
    __check(result,host&&host.textContent.includes('ipc-2')&&actions.join('|')==='connect|install'&&
      !host.querySelector('select,button:disabled,[data-workspace-action]'),'incorrect remote host menu');
    await close(host);
  }
  var button=document.querySelector('[data-canvas-add="'+id+'"]');
  var workspace=document.querySelector('[data-workspace-add]');
  __check(result,document.querySelectorAll('[data-canvas-add]').length===1 && !!button,'only the eligible runtime offers Add connection');
  __check(result,document.querySelectorAll('[data-workspace-add]').length===1 && !!workspace,'one workspace Add device expected');
  if(id==='rtA'){
    __check(result,document.querySelectorAll('.react-flow__node-endpoint button').length===1,'unexpected plus on an unrelated connection');
  }
  if(!button || !workspace){__finishMeasure(result);return;}
  button.click();
  setTimeout(function(){
    var drawer=document.querySelector('aside[data-target-runtime-id="'+id+'"]');
    __check(result,drawer&&drawer.textContent.includes('pi-1 › Line A'),'wrong runtime destination');
    if(!drawer){__finishMeasure(result);return;}
    var labels=Array.from(drawer.querySelectorAll('section[role="group"]'),group=>group.getAttribute('aria-label'));
    var expected=id==='rt1'?'Simulation|Devices and I/O|Advanced integrations':'Devices and I/O|Advanced integrations';
    __check(result,labels.join('|')===expected,'incorrect or hidden groups: '+labels.join('|'));
    __check(result,drawer.textContent.includes('Modbus TCP') && drawer.textContent.includes('Mesh / Zenoh'),'protocol names absent');
    __check(result,!drawer.querySelector('button:disabled')&&!document.querySelector('[data-workspace-add]'),'unavailable actions while picking a connection');
    var close=drawer.querySelector('button[aria-label="Close"]');
    if(close)close.click();
    setTimeout(function(){
      var add=document.querySelector('[data-workspace-add]');
      if(add)add.click();
      setTimeout(function(){
        var choices=document.querySelectorAll('aside [data-workspace-action]');
        __check(result,choices.length===3&&Array.from(choices).every(choice=>!choice.disabled),'workspace menu did not offer three usable choices');
        __finishMeasure(result);
      },180);
    },180);
  },180);
}
function __measure(renderContractRuntimeId,menuTarget){
  function rc(el){var r=el.getBoundingClientRect();return {x:r.left,y:r.top,r:r.right,b:r.bottom};}
  function ov(a,b){return a.x<b.r&&b.x<a.r&&a.y<b.b&&b.y<a.b;}
  function contains(a,b){var t=3;return a.x<=b.x+t&&a.y<=b.y+t&&a.r>=b.r-t&&a.b>=b.b-t;}
  var nodes=[].slice.call(document.querySelectorAll('.react-flow__node'));
  var items=nodes.map(function(n){return {id:n.getAttribute('data-id'),rc:rc(n)};});
  var bad=[];
  for(var i=0;i<items.length;i++)for(var j=i+1;j<items.length;j++){
    var A=items[i].rc,B=items[j].rc;
    if(ov(A,B)&&!contains(A,B)&&!contains(B,A)){
      var ox=Math.min(A.r,B.r)-Math.max(A.x,B.x),oy=Math.min(A.b,B.b)-Math.max(A.y,B.y);
      if(ox>4&&oy>4)bad.push(items[i].id+' x '+items[j].id+' ('+Math.round(ox)+'x'+Math.round(oy)+')');
    }
  }
  var result={count:items.length,overlaps:bad,renderFailures:[]};
  __check(result,nodes.length>0&&window.__edgeWait.measured===nodes.length,'unmeasured canvas nodes');
  __check(result,document.querySelector('.react-flow__edge path[d]'),'no drawn connections');
  __checkCells(result,menuTarget);
  if(menuTarget){__checkMenus(result,menuTarget);return;}
  if(!renderContractRuntimeId){__finishMeasure(result);return;}

  __check(result,__edgeIsDashed(result,'link:degraded')===false,'degraded proven link must render solid');
  __check(result,__edgeIsDashed(result,'link:error')===false,'error proven link must render solid');
  __check(result,__edgeIsDashed(result,'link:future')===true,'unrecognized future link must render dashed');
  __checkHealthEdge(result,'link:degraded','Degraded','Peer handshake is retrying.','var(--vscode-charts-yellow, var(--vscode-editorWarning-foreground, #e0b341))');
  __checkHealthEdge(result,'link:error','Error','Peer certificate was rejected.','var(--vscode-charts-red, var(--vscode-errorForeground, #f0584f))');
  __checkHealthEdge(result,'link:configured','Configured','Waiting for runtime restart.',null);
  __check(result,__edgeIsDashed(result,'link:mesh-degraded')===false,'degraded proven mesh peer must render solid');
  __check(result,__edgeIsDashed(result,'link:mesh-error')===false,'error proven mesh peer must render solid');
  __checkHealthEdge(result,'link:mesh-degraded','Degraded','Mesh peer latency is elevated.','var(--vscode-charts-yellow, var(--vscode-editorWarning-foreground, #e0b341))');
  __checkHealthEdge(result,'link:mesh-error','Error','Mesh peer authentication failed.','var(--vscode-charts-red, var(--vscode-errorForeground, #f0584f))');
  var structuralMeshEdge=document.querySelector('.react-flow__edge[data-id="mesh-endpoint:mesh"]');
  __check(result,Boolean(structuralMeshEdge),'mesh endpoint must remain connected to the shared bus');
  __check(result,!structuralMeshEdge||!structuralMeshEdge.querySelector('[data-link-health]'),'structural mesh drop must not create a meaningless interactive Link target');
  var configuredRuntime=document.querySelector('.react-flow__node[data-id="runtime:configured"]');
  __check(result,Boolean(configuredRuntime),'missing configured runtime node');
  if(configuredRuntime){
    var configuredText=(configuredRuntime.textContent||'').replace(/\\s+/g,' ').trim();
    var configuredPills=[].slice.call(configuredRuntime.querySelectorAll('[title="stopped"]')).map(function(node){
      return (node.textContent||'').replace(/\\s+/g,' ').trim();
    });
    __check(result,configuredPills.indexOf('Stopped')>=0,'configured runtime must show the state word the server gives, Stopped (got '+JSON.stringify(configuredPills)+')');
    __check(result,configuredText.indexOf('Configured only')<0&&configuredText.indexOf('configured_policy')<0&&configuredText.indexOf('stopped')<0,'configured runtime must not expose private or raw backend labels');
  }
  var disabledEndpoint=document.querySelector('.react-flow__node[data-id="endpoint:disabled"]');
  __check(result,Boolean(disabledEndpoint),'missing disabled endpoint node');
  if(disabledEndpoint){
    var disabledLabels=[].slice.call(disabledEndpoint.querySelectorAll('[title="disabled"]')).map(function(node){
      return (node.textContent||'').replace(/\\s+/g,' ').trim();
    });
    __check(result,disabledLabels.indexOf('Disabled')>=0,'disabled endpoint must expose the Disabled product label (got '+JSON.stringify(disabledLabels)+')');
  }
  for(var managedState of [
    ['runtime:managed-starting','Starting'],
    ['runtime:managed-stopping','Stopping'],
    ['runtime:managed-unavailable','Status unavailable'],
  ]){
    var managedNode=document.querySelector('.react-flow__node[data-id="'+managedState[0]+'"]');
    __check(result,Boolean(managedNode),'missing '+managedState[0]+' node');
    if(managedNode){
      var managedText=(managedNode.textContent||'').replace(/\\s+/g,' ').trim();
      var managedNormalized=managedText.toLowerCase().replace(/\\s+/g,'');
      var expectedNormalized=managedState[1].toLowerCase().replace(/\\s+/g,'');
      __check(result,managedNormalized.indexOf(expectedNormalized)>=0,managedState[0]+' must expose '+managedState[1]+' on the node (got "'+managedText+'")');
    }
  }
  var errorTarget=document.querySelector('.react-flow__edge[data-id="link:error"] [data-link-health]');
  if(errorTarget){
    errorTarget.dispatchEvent(new MouseEvent('mouseover',{bubbles:true,cancelable:true,view:window}));
    errorTarget.focus();
  }

  setTimeout(function(){
    __checkHealthTooltip(result,'link:error','Error','Peer certificate was rejected.');
    var degradedTarget=document.querySelector('.react-flow__edge[data-id="link:degraded"] [data-link-health]');
    if(degradedTarget){
      degradedTarget.dispatchEvent(new MouseEvent('mouseover',{bubbles:true,cancelable:true,view:window}));
      degradedTarget.focus();
    }
    setTimeout(function(){
      __checkHealthTooltip(result,'link:degraded','Degraded','Peer handshake is retrying.');
      var runtime=document.querySelector('.react-flow__node[data-id="'+renderContractRuntimeId+'"]');
      __check(result,Boolean(runtime),'missing managed-unavailable runtime node');
      if(!runtime){__finishMeasure(result);return;}
      runtime.dispatchEvent(new MouseEvent('click',{bubbles:true,cancelable:true,view:window}));
      setTimeout(function(){
        var inspector=document.querySelector('aside[aria-label="Node summary"]');
        __check(result,Boolean(inspector),'managed-unavailable node must open its inspector');
        if(inspector){
          var text=(inspector.textContent||'').replace(/\\s+/g,' ').trim();
          var primary=inspector.querySelector('button.trust-button--primary');
          __check(result,text.indexOf('Status unavailable')>=0,'inspector must show Status unavailable');
          __check(result,!/\\bStopped\\b/.test(text),'managed-unavailable runtime must not render as Stopped');
          __check(result,Boolean(primary),'managed-unavailable inspector must render a primary action');
          if(primary){
            __check(result,(primary.textContent||'').trim()==='Start','managed-unavailable primary action must stay Start');
            __check(result,primary.disabled===true,'managed-unavailable Start must be disabled');
          }
        }
        __finishMeasure(result);
      },200);
    },50);
  },50);
}
`;

function harnessHtml(fixture) {
  return `<!DOCTYPE html><html><head><meta charset="UTF-8"/>
<link rel="stylesheet" href="${pathToFileURL(CSS).href}"/>
<style>*{box-sizing:border-box;margin:0;padding:0}html,body,#root{width:100%;height:100%;overflow:hidden;background:#0f1116;color:#eef1f5;font-family:system-ui,sans-serif}</style>
</head><body><div id="root"></div>
<script>window.sent=[];window.acquireVsCodeApi=function(){return{postMessage(m){window.sent.push(m);},getState(){},setState(){}}};</script>
<script>window.__NC__=${JSON.stringify(fixture.nc)};</script>
<script>${MEASURE}
// The parent launches a real-time browser. Its measurements run after ResizeObserver
// and React Flow have had a chance to draw the graph, including Edit's extra nodes.
window.measureCanvas = function() {
  __measure(${JSON.stringify(fixture.renderContractRuntimeId ?? null)},${JSON.stringify(fixture.menuTarget ?? null)});
};
</script>
<script src="${pathToFileURL(BUNDLE).href}"></script>
</body></html>`;
}

// Playwright expects an absolute path even when the probe used a name on PATH.
function resolveExecutable(selected) {
  if (path.basename(selected) !== selected) return path.resolve(selected);
  const suffixes = process.platform === "win32" ? ["", ".exe"] : [""];
  for (const dir of (process.env.PATH ?? "").split(path.delimiter)) {
    for (const suffix of suffixes) {
      const candidate = path.resolve(dir, selected + suffix);
      if (fs.existsSync(candidate)) return candidate;
    }
  }
  throw new Error("Cannot locate " + selected);
}

// Keep the browser and its profile within the bounded Rust browser-command process.
// Chrome's virtual clock can expire before ResizeObserver delivers the first layout.
// Specification 25 §2. Exercise the actual toolbar, Scan from, result and form together.
// Both programs can take this protocol. The one selected for Run must never win over the scan origin.
async function checkDiscoveryDestination(page) {
  const assert = require("node:assert/strict");
  const graph = structuredClone(FIXTURES[0].nc);
  graph.defaultRuntimeId = "rt1";
  graph.hosts[0].runtimes[0].runTarget = true;
  graph.hosts[0].runtimes.push({
    ...rt("rt2", "Line B", ["modbus_tcp"]),
    discovery: { ready: true }, controlEndpoint: "tcp://192.0.2.2:5680",
  });
  const protocol = {
    id: "modbus_tcp", title: "Modbus TCP", actions: ["add", "test", "discover"],
    supports_test: true, supports_multi_instance: true, fields: [], instances: [],
  };
  const choices = { groups: GROUPS, menu: true, schema: { protocols: [protocol] },
    reachable: true, can_save: true, connections: {} };
  graph.addOptions = {
    rt1: { ...choices, destination: "pi-1 › Line A" },
    rt2: { ...choices, destination: "pi-1 › Line B" },
  };
  graph.discoveryProtocols = { this_host: ["ads"], rt1: ["ads"], rt2: ["modbus_tcp"] };
  await page.evaluate(graph => window.postMessage({ type: "graph", graph }, "*"), graph);
  const press = name => page.getByRole("button", { name, exact: typeof name === "string" }).click();
  await press("Search for devices");
  await press("More search options");
  await press(/Advanced scan settings/);
  const pane = page.locator('aside[aria-label="Discover devices"]');
  await pane.locator("select").selectOption("rt2");
  await pane.getByText("Modbus devices", { exact: true }).waitFor();
  await pane.getByRole("checkbox").first().check();
  await press("Scan");
  const scan = await page.evaluate(() => window.sent.find(m => m.type === "discover"));
  assert.equal(scan.request.origin, "rt2");
  await page.evaluate(({ sessionId, requestId }) => {
    window.postMessage({ type: "meta", discoveredAds: [
      { id: "meter", draft_runtime_id: "rt2", on_canvas: false, imported_ads_symbols: [] },
    ] }, "*");
    window.postMessage({ type: "discoverResults", sessionId, requestId, candidates: [
      { id: "meter", originRuntimeId: "rt2", protocol: "modbus_tcp", label: "Pump meter",
        source: "scan", confidence: "confirmed", params: { address: "192.0.2.7:502", unit_id: 7 } },
    ] }, "*");
  }, scan);
  await press("+ Add");
  assert.match(await page.locator('aside[aria-label="Add device"]').innerText(), /Line B/);
  await press("Test");
  assert.equal(await page.evaluate(() => window.sent.find(m => m.type === "commTest")?.runtimeId), "rt2");

  // Specification 25 §2. The main preview must also open the picker for B.
  // An older advanced result with the same ID cannot supply its selection.
  await press("Search for devices");
  await page.evaluate(() => {
    const candidate = {
      id: "meter", protocol: "ads", label: "Mixer", source: "ads_identify", confidence: "confirmed",
      params: { name: "Mixer", host: "192.0.2.7", ams_net_id: "5.1.2.3.1.1",
        ams_port: 852, responding_ads_ports: [852, 853] },
    };
    window.postMessage({ type: "meta", discoveredAds: [{ id: "meter", draft_runtime_id: "rt1",
      imported_ads_symbols: [{ port: 852, paths: ["MAIN.Level"] }] }] }, "*");
    window.postMessage({ type: "deviceSearchResults", running: false, result: { sources: [], cards: [{
      id: "mixer", label: "Mixer", address: "192.0.2.7", via: "Ethernet", protocols: ["ADS"],
      actions: [{ kind: "service", label: "Choose ADS tags for Line B", runtimeId: "rt2", candidate }],
    }] } }, "*");
  });
  await press("Choose ADS tags for Line B");
  const picker = page.locator('aside[aria-label="Browse ADS tags"]');
  assert.match(await picker.innerText(), /Line B/);
  const browse = await page.evaluate(() => window.sent.find(m => m.type === "browseSymbols"));
  assert.equal(browse.source.runtimeId, "rt2");
  assert.equal(browse.target.ams_net_id, "5.1.2.3.1.1");
  assert.equal(browse.target.ams_port, 852);
  assert.deepEqual(browse.target.responding_ads_ports, [852, 853]);
  assert.equal(browse.target.imported_ads_symbols, undefined);
  assert.equal(await page.evaluate(() => window.sent.some(m =>
    ["addAdsDevice", "addAdsTagsBatch", "commSave", "commApplyLive"].includes(m.type))), false);
  await page.evaluate(({ browseSessionId, browseRequestId }) => window.postMessage({
    type: "symbolTree", browseSessionId, browseRequestId, tree: [
      { id: "ads:symbol:MAIN.Level", name: "Level", path: "MAIN.Level", type: "REAL", children: [] },
    ],
  }, "*"), browse);
  await picker.getByRole("checkbox", { name: "Select MAIN.Level" }).check();
  const imported = await page.evaluate(() => window.sent.find(m => m.type === "addAdsTagsBatch"));
  assert.equal(imported.runtimeId, "rt2");
  assert.deepEqual(imported.selections, [{ port: 852, paths: ["MAIN.Level"] }]);
}

async function renderFixture(chrome, file, edit, checkDiscovery) {
  const { chromium } = require("playwright-core");
  const executablePath = resolveExecutable(chrome);
  const browser = await chromium.launch({ executablePath, args: ["--disable-gpu", "--hide-scrollbars"] });
  try {
    const page = await browser.newPage({ viewport: { width: 1600, height: 900 } });
    const errors = [];
    page.on("pageerror", error => errors.push(error));
    await page.goto(pathToFileURL(file).href);
    await page.evaluate(() => document.fonts.ready.then(() => undefined));
    if (edit) await page.locator("[data-canvas-edit]").click();
    await page.evaluate((editing) => {
      const start = performance.now();
      let stable = 0;
      function measureWhenReady() {
        const nodes = Array.from(document.querySelectorAll(".react-flow__node"));
        const measured = nodes.filter(n => {
          const rect = n.getBoundingClientRect();
          return rect.width && rect.height && getComputedStyle(n).visibility !== "hidden";
        }).length;
        const paths = document.querySelectorAll(".react-flow__edge path[d]").length;
        const modeReady = !editing || document.querySelector(".react-flow__node-slot");
        stable = modeReady && paths && nodes.length === measured ? stable + 1 : 0;
        const waitedMs = Math.round(performance.now() - start);
        if (stable < 2 && waitedMs < 3000) return requestAnimationFrame(measureWhenReady);
        window.__edgeWait = {
          waitedMs, paths, measured, nodes: nodes.length, fonts: document.fonts.status,
          edges: document.querySelectorAll(".react-flow__edge").length,
          viewport: !!document.querySelector(".react-flow__viewport"),
        };
        window.measureCanvas();
      }
      requestAnimationFrame(measureWhenReady);
    }, edit);
    const result = await page.locator("#nc-geom-result").textContent();
    if (checkDiscovery) await checkDiscoveryDestination(page);
    if (errors.length) throw errors[0];
    process.stdout.write(result);
  } finally {
    await browser.close();
  }
}

function main() {
  if (!fs.existsSync(BUNDLE)) {
    console.error(`[canvas-geometry] bundle not found at ${BUNDLE} — run \`npm run build:network-canvas\` first.`);
    process.exit(1);
  }
  const chrome = findChrome();
  if (!chrome) {
    const message = "no Chromium found (set CHROME=/path). Render contract not gated here.";
    if (process.argv.includes("--require-browser")) {
      console.error(`[canvas-geometry] ${message} --require-browser forbids skipping.`);
      process.exit(1);
    }
    console.warn(`[canvas-geometry] SKIP — ${message}`);
    process.exit(0);
  }

  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "nc-geom-"));
  let failures = 0;
  for (const fixture of FIXTURES) {
    const file = path.join(tmp, `${fixture.name.replace(/\W+/g, "_")}.html`);
    fs.writeFileSync(file, harnessHtml(fixture));
    let payload;
    try {
      console.error(`[canvas-geometry] fixture=${fixture.name} start`);
      payload = runBrowser("render", process.execPath, [
        __filename, "--render-fixture", chrome, file, fixture.edit ? "edit" : "view",
        fixture === FIXTURES[0] ? "discovery" : "geometry",
      ]);
    } catch (err) {
      console.error(`[canvas-geometry] ${fixture.name}: chromium failed — ${err.message}`);
      console.error(`[canvas-geometry] executable=${chrome} status=${err.status} signal=${err.signal}`);
      if (err.stderr) console.error(String(err.stderr));
      failures++;
      continue;
    }
    let result;
    try {
      result = JSON.parse(payload);
    } catch (e) {
      console.error(`[canvas-geometry] ${fixture.name}: bad measurement JSON`);
      failures++;
      continue;
    }
    let fixtureFailed = false;
    if (result.overlaps.length > 0) {
      console.error(`[canvas-geometry] ✗ ${fixture.name}: ${result.overlaps.length} overlap(s) of ${result.count} nodes`);
      for (const o of result.overlaps) {
        console.error(`    ${o}`);
      }
      fixtureFailed = true;
    }
    const renderFailures = Array.isArray(result.renderFailures) ? result.renderFailures : [];
    if (renderFailures.length > 0) {
      console.error(`[canvas-geometry] ✗ ${fixture.name}: ${renderFailures.length} rendered contract failure(s)`);
      for (const failure of renderFailures) {
        console.error(`    ${failure}`);
      }
      fixtureFailed = true;
    }
    if (fixtureFailed) {
      // What the page held when it was measured, so that a failure names its state (G175).
      const wait = result.edgeWait;
      console.error(
        `    state: ${result.count} nodes; ${wait ? `${wait.edges} edges (${wait.paths} paths) after waiting ${wait.waitedMs} ms for them; ${wait.measured} of ${wait.nodes} nodes measured, fonts ${wait.fonts}, viewport ${wait.viewport ? "present" : "absent"}` : "no edge wait recorded"}; ${result.edgesAtEnd} edges at the end`
      );
      failures++;
    } else {
      console.log(`[canvas-geometry] ✓ ${fixture.name}: no overlaps (${result.count} nodes)`);
      if (fixture.renderContractRuntimeId) {
        console.log(`[canvas-geometry] ✓ ${fixture.name}: rendered status contract`);
      }
    }
  }
  fs.rmSync(tmp, { recursive: true, force: true });
  if (failures > 0) {
    console.error(`[canvas-geometry] FAILED (${failures} fixture(s))`);
    process.exit(1);
  }
  console.log("[canvas-geometry] OK");
}

if (process.argv[2] === "--render-fixture") {
  renderFixture(process.argv[3], process.argv[4], process.argv[5] === "edit", process.argv[6] === "discovery").catch(error => {
    console.error(error);
    process.exitCode = 1;
  });
} else {
  main();
}
