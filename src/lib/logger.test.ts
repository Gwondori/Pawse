import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const { invokeMock } = vi.hoisted(() => ({ invokeMock: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({
    invoke: (...args: unknown[]) => invokeMock(...args),
}));

const originalConsole = { ...console };

describe("initLogger", () => {
    const setPath = (pathname: string) => {
        // happy-dom's history.pushState doesn't update window.location,
        // so drive the URL through its own test helper instead.
        // @ts-expect-error happy-dom-only global
        window.happyDOM.setURL(`http://localhost:3000${pathname}`);
    };

    beforeEach(() => {
        invokeMock.mockClear();
        invokeMock.mockResolvedValue(undefined);
        vi.resetModules();
        setPath("/");
    });

    afterEach(() => {
        Object.assign(console, originalConsole);
    });

    it("relays console.log to the Rust logger as level=info", async () => {
        const { initLogger } = await import("./logger");
        initLogger();

        console.log("hello", { a: 1 });

        expect(invokeMock).toHaveBeenCalledWith("relay_log", {
            level: "info",
            message: 'hello {"a":1}',
            source: "frontend",
        });
    });

    it("maps console.warn/error/debug to their matching levels", async () => {
        const { initLogger } = await import("./logger");
        initLogger();

        console.warn("careful");
        console.error("boom");
        console.debug("trace");

        expect(invokeMock).toHaveBeenNthCalledWith(1, "relay_log", {
            level: "warn",
            message: "careful",
            source: "frontend",
        });
        expect(invokeMock).toHaveBeenNthCalledWith(2, "relay_log", {
            level: "error",
            message: "boom",
            source: "frontend",
        });
        expect(invokeMock).toHaveBeenNthCalledWith(3, "relay_log", {
            level: "debug",
            message: "trace",
            source: "frontend",
        });
    });

    it("does not patch console inside the log-viewer window (avoids feedback loop)", async () => {
        setPath("/log-viewer");
        const { initLogger } = await import("./logger");
        initLogger();

        console.log("should not relay");

        expect(invokeMock).not.toHaveBeenCalled();
    });
});
