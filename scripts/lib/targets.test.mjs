import { describe, expect, it } from "vitest";

import { buildableTargets, resolveTargets, TARGETS, usesContainer } from "./targets.mjs";

describe("buildableTargets", () => {
    it("covers every target on macOS", () => {
        expect(buildableTargets("darwin").sort()).toEqual(
            ["android", "ios", "linux", "macos", "windows"]
        );
    });

    it("drops macOS and iOS on Linux", () => {
        expect(buildableTargets("linux").sort()).toEqual(["android", "linux", "windows"]);
    });
});

describe("usesContainer", () => {
    it("is false for a target the host builds natively", () => {
        expect(usesContainer(TARGETS.macos, "darwin")).toBe(false);
        expect(usesContainer(TARGETS.android, "darwin")).toBe(false);
    });

    it("is true for a desktop target from another platform", () => {
        expect(usesContainer(TARGETS.windows, "darwin")).toBe(true);
        expect(usesContainer(TARGETS.linux, "darwin")).toBe(true);
    });
});

describe("resolveTargets", () => {
    it("defaults to the desktop bundle of the host", () => {
        expect(resolveTargets({}, "darwin")).toEqual(["macos"]);
        expect(resolveTargets({}, "win32")).toEqual(["windows"]);
    });

    it("builds everything the host can with --all", () => {
        expect(resolveTargets({ all: true }, "darwin").sort()).toEqual(
            ["android", "ios", "linux", "macos", "windows"]
        );
    });

    it("expands group names", () => {
        expect(resolveTargets({ targets: ["desktop"] }, "darwin")).toEqual(
            ["macos", "windows", "linux"]
        );
        expect(resolveTargets({ targets: ["mobile"] }, "darwin")).toEqual(["android", "ios"]);
    });

    it("removes duplicates from a mixed list", () => {
        expect(resolveTargets({ targets: ["desktop", "macos"] }, "darwin")).toEqual(
            ["macos", "windows", "linux"]
        );
    });

    it("rejects an unknown target", () => {
        expect(() => resolveTargets({ targets: ["freebsd"] }, "darwin")).toThrow(/unknown target/);
    });

    it("rejects a target this platform cannot build", () => {
        expect(() => resolveTargets({ targets: ["ios"] }, "linux")).toThrow(/cannot be built/);
        expect(() => resolveTargets({ targets: ["macos"] }, "win32")).toThrow(/cannot be built/);
    });
});
