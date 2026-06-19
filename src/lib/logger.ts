import { invoke } from "@tauri-apps/api/core";

const original = {
    log: console.log.bind(console),
    info: console.info.bind(console),
    warn: console.warn.bind(console),
    error: console.error.bind(console),
    debug: console.debug.bind(console),
};

function formatArgs(args: unknown[]): string {
    return args
        .map((a) => (typeof a === "object" && a !== null ? JSON.stringify(a) : String(a)))
        .join(" ");
}

function relayToRust(level: string, message: string) {
    invoke("relay_log", { level, message, source: "frontend" }).catch(() => {});
}

export function initLogger() {
    // Do not intercept console in the log viewer itself — prevents feedback loops.
    if (window.location.pathname === "/log-viewer") {
        return;
    }

    console.log = (...args: unknown[]) => {
        original.log(...args);
        relayToRust("info", formatArgs(args));
    };
    console.info = (...args: unknown[]) => {
        original.info(...args);
        relayToRust("info", formatArgs(args));
    };
    console.warn = (...args: unknown[]) => {
        original.warn(...args);
        relayToRust("warn", formatArgs(args));
    };
    console.error = (...args: unknown[]) => {
        original.error(...args);
        relayToRust("error", formatArgs(args));
    };
    console.debug = (...args: unknown[]) => {
        original.debug(...args);
        relayToRust("debug", formatArgs(args));
    };
}
