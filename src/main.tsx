import React from "react";
import ReactDOM from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";

import AppRouter, { OVERLAY_PATH, PET_CHAT_PATH } from "./routers/AppRouter";
import { initLogger } from "./lib/logger";

initLogger();

// 오버레이 창은 배경이 투명해야 하므로 첫 렌더 전에 표시 클래스를 붙인다.
if (window.location.pathname === OVERLAY_PATH) {
    document.documentElement.classList.add("overlay-mode");
}
// 대화창도 배경이 투명하다.
if (window.location.pathname === PET_CHAT_PATH) {
    document.documentElement.classList.add("chat-mode");
}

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
