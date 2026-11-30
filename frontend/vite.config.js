import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
// The UI is served by the local PiBench server in production.  During
// development Vite proxies the API and the WebSocket to it, so the browser
// sees a single origin.
export default defineConfig({
    plugins: [react()],
    server: {
        port: 5173,
        strictPort: true,
        proxy: {
            "/api": { target: "http://127.0.0.1:7788", changeOrigin: false },
            "/components": { target: "http://127.0.0.1:7788", changeOrigin: false },
            "/ws": { target: "ws://127.0.0.1:7788", ws: true },
        },
    },
    build: {
        target: "es2020",
        outDir: "dist",
        sourcemap: false,
        chunkSizeWarningLimit: 4096,
    },
    worker: { format: "es" },
});
