import React from "react";
import ReactDOM from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";

import AppRouter from "./routers/AppRouter";
import { initLogger } from "./lib/logger";

initLogger();

// Ctrl+Alt+L: toggle the log viewer window (main window only).
if (window.location.pathname !== "/log-viewer") {
    document.addEventListener("keydown", (e) => {
        if (e.ctrlKey && e.altKey && e.code === "KeyL") {
            e.preventDefault();
            invoke("toggle_log_window").catch(() => {});
        }
    });
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
    <React.StrictMode>
        <AppRouter />
    </React.StrictMode>,
);
