import { describe, expect, it } from "vitest";

import bundledManifest from "../../../public/sprites/sprite.json";
import { cellOrigin, frameAt, parseManifest, type SpriteAnimation } from "./spriteManifest";

const VALID = {
    cellWidth: 100,
    cellHeight: 80,
    anchorX: 50,
    anchorY: 70,
    bodyWidth: 90,
    sheets: { main: { url: "main.png", columns: 4, rows: 2 } },
    poses: {
        idle: { sheet: "main", frames: [0, 1], fps: 4 },
        walk: { sheet: "main", frames: [4, 5, 6, 7], stepRatio: 0.25 },
        fall: { sheet: "main", frames: [2] },
        held: { sheet: "main", frames: [3] },
    },
};

describe("parseManifest", () => {
    it("accepts a manifest that follows the contract", () => {
        const manifest = parseManifest(VALID);
        expect(manifest.poses.walk.stepRatio).toBe(0.25);
        expect(manifest.sheets.main.columns).toBe(4);
    });

    it("accepts the bundled sprite manifest", () => {
        expect(() => parseManifest(bundledManifest)).not.toThrow();
    });

    it("rejects a missing pose", () => {
        const { held: _held, ...poses } = VALID.poses;
        expect(() => parseManifest({ ...VALID, poses })).toThrow(/poses.held/);
    });

    it("rejects a frame outside the sheet", () => {
        const poses = { ...VALID.poses, fall: { sheet: "main", frames: [8] } };
        expect(() => parseManifest({ ...VALID, poses })).toThrow(/poses.fall.frames\[0\]/);
    });

    it("rejects an animation with several frames but no timing", () => {
        const poses = { ...VALID.poses, idle: { sheet: "main", frames: [0, 1] } };
        expect(() => parseManifest({ ...VALID, poses })).toThrow(/fps나 stepRatio/);
    });
});

describe("frameAt", () => {
    const timed: SpriteAnimation = { sheet: "main", frames: [10, 11, 12], fps: 4 };
    const stepped: SpriteAnimation = { sheet: "main", frames: [20, 21], stepRatio: 0.5 };

    it("advances timed animations by fps and loops", () => {
        expect(frameAt(timed, 0, 0, 40)).toBe(10);
        expect(frameAt(timed, 0.25, 0, 40)).toBe(11);
        expect(frameAt(timed, 0.75, 0, 40)).toBe(10);
    });

    it("advances walking animations by distance relative to body size", () => {
        expect(frameAt(stepped, 9, 19, 40)).toBe(20);
        expect(frameAt(stepped, 0, 20, 40)).toBe(21);
        expect(frameAt(stepped, 0, 40, 40)).toBe(20);
    });

    it("keeps a single frame still", () => {
        expect(frameAt({ sheet: "main", frames: [7] }, 3, 100, 40)).toBe(7);
    });
});

describe("cellOrigin", () => {
    it("walks the sheet row by row", () => {
        const manifest = parseManifest(VALID);
        expect(cellOrigin(5, manifest.sheets.main, manifest)).toEqual({ sx: 100, sy: 80 });
    });
});
