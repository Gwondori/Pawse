import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";

// @ts-expect-error process is a nodejs global
const host = process.env.TAURI_DEV_HOST;

// https://vitejs.dev/config/
export default defineConfig(async () => ({
    plugins: [react()],

    // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
    //
    // 1. prevent vite from obscuring rust errors
    clearScreen: false,
    // 2. tauri expects a fixed port, fail if that port is not available
    server: {
        port: 1420,
        strictPort: true,
        host: host ? true : false, // TAURI_DEV_HOST 설정 시 0.0.0.0 바인딩(기기+localhost 동시 접근)
        hmr: host ? {
            protocol: "ws",
            host,
            port: 1421,
        } : undefined,
        watch: {
            // 3. tell vite to ignore watching `src-tauri`
            ignored: ["**/src-tauri/**"],
        },
    },

    test: {
        environment: "happy-dom",
        globals: true,
        setupFiles: "./vitest.setup.ts",
    },
}));
