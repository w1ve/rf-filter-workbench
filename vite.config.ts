import { defineConfig } from "vite";

// The Tauri dev server and the packaged build both load this frontend.
// Port 1420 is fixed so that tauri.conf.json can point at it.
export default defineConfig({
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: "127.0.0.1",
    watch: { ignored: ["**/src-tauri/**", "**/target/**"] },
  },
  build: {
    target: "chrome105",
    outDir: "dist",
    emptyOutDir: true,
    sourcemap: false,
  },
});
