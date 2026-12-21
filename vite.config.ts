import { defineConfig } from "vite";
import solid from "vite-plugin-solid";

// The Tauri dev server must listen on all interfaces and accept the sandbox
// preview host, otherwise the embedded webview (and the browser preview) cannot
// reach it.
export default defineConfig({
  root: "src",
  publicDir: "public",
  plugins: [solid()],
  clearScreen: false,
  server: {
    host: "0.0.0.0",
    port: 1420,
    strictPort: true,
    allowedHosts: true,
    // Leave the HMR host unset: Vite reuses the hostname the page was loaded
    // from (localhost in the Tauri webview, the preview host in a browser).
    // Pinning it to 0.0.0.0 makes the browser dial an unroutable address, so HMR
    // silently dies in the live preview.
    hmr: { protocol: "ws" },
    watch: { ignored: ["**/src-tauri/**", "**/crates/**", "**/target/**"] },
  },
  envPrefix: ["VITE_", "TAURI_"],
  build: {
    outDir: "../dist",
    emptyOutDir: true,
    target: "es2021",
    minify: "esbuild",
    sourcemap: false,
  },
});
