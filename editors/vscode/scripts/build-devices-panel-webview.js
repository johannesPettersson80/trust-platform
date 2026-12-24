#!/usr/bin/env node

const esbuild = require("esbuild");
const path = require("path");
const fs = require("fs");

const root = path.resolve(__dirname, "..");
const outDir = path.join(root, "media");
const isWatch = process.argv.includes("--watch");

if (!fs.existsSync(outDir)) {
  fs.mkdirSync(outDir, { recursive: true });
}

const buildOptions = {
  entryPoints: [path.join(root, "src", "devicesPanel", "webview", "main.tsx")],
  bundle: true,
  outfile: path.join(outDir, "devicesPanelWebview.js"),
  platform: "browser",
  target: ["es2020"],
  format: "iife",
  // As the type check of tsconfig.webview.json reads it: a component needs no React import of its own.
  jsx: "automatic",
  sourcemap: true,
  minify: !isWatch,
  loader: {
    ".tsx": "tsx",
    ".ts": "ts",
    ".jsx": "jsx",
    ".js": "js",
    ".css": "css",
  },
  define: {
    "process.env.NODE_ENV": isWatch ? '"development"' : '"production"',
  },
  logLevel: "info",
};

async function build() {
  try {
    if (isWatch) {
      const ctx = await esbuild.context(buildOptions);
      await ctx.watch();
      console.log("👀 Watching for Devices & Connections changes...");
    } else {
      await esbuild.build(buildOptions);
      console.log("✅ Devices & Connections webview built successfully");
    }
  } catch (error) {
    console.error("❌ Devices & Connections webview build failed:", error);
    process.exit(1);
  }
}

build();
