import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import process from "node:process";
import { fileURLToPath } from "node:url";

const host = process.env.TAURI_DEV_HOST;

// The UI lives in ui/ and is built into dist/, which Tauri bundles.
export default defineConfig(({ command }) => ({
  root: "ui",
  // Real pictures for the mocks (scripts/mock_pictures.py), served by the dev server only.
  publicDir: command === "serve" ? "dev-public" : false,
  // root is ui/, so point the plugin at the svelte.config.js that sits next to this file.
  plugins: [svelte({ configFile: fileURLToPath(new URL("./svelte.config.js", import.meta.url)) })],
  build: {
    outDir: "../dist",
    emptyOutDir: true,
    // One page per window: the main window and the palette.
    rollupOptions: {
      input: {
        main: fileURLToPath(new URL("./ui/index.html", import.meta.url)),
        palette: fileURLToPath(new URL("./ui/palette.html", import.meta.url)),
      },
    },
  },
  // Tauri expects a fixed port and its own error output.
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || "127.0.0.1",
    hmr: host ? { protocol: "ws", host, port: 1421 } : undefined,
    watch: { ignored: ["**/src-tauri/**", "**/crates/**", "**/target/**", "**/legacy/**"] },
  },
  test: {
    include: ["src/**/*.test.ts"],
  },
}));
