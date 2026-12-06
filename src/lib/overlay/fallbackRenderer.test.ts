import { describe, expect, it } from "vitest";

import { petBody } from "./fallbackRenderer";
import type { PetFrame } from "./motion";

const FRAME: PetFrame = {
    view: { id: 1, name: null, nameVisible: false, topHeight: 60, species: "rabbit", x: 100, y: 200, size: 20, furColor: 0xf2efea, pattern: "solid", facing: 1, pose: "idle", outro: false, speech: null },
    x: 100,
    y: 200,
    scaleX: 1,
};

describe("petBody", () => {
    it("puts the feet at the bottom center", () => {
        expect(petBody(FRAME, 0)).toEqual({ left: 90, top: 180, width: 20, height: 20 });
    });

    it("uses the interpolated position rather than the snapshot one", () => {
        const body = petBody({ ...FRAME, x: 104 }, 0);
        expect(body.left).toBe(94);
    });

    it("stretches a falling pet vertically", () => {
        const body = petBody({ ...FRAME, view: { ...FRAME.view, pose: "fall" } }, 0);
        expect(body.height).toBeGreaterThan(FRAME.view.size);
        expect(body.top + body.height).toBeCloseTo(FRAME.y);
    });

    it("stretches a held pet more than a falling one", () => {
        const held = petBody({ ...FRAME, view: { ...FRAME.view, pose: "held" } }, 0);
        const fall = petBody({ ...FRAME, view: { ...FRAME.view, pose: "fall" } }, 0);
        expect(held.height).toBeGreaterThan(fall.height);
        expect(held.top + held.height).toBeCloseTo(FRAME.y);
    });

    it("never sinks a walking pet below its feet", () => {
        for (let now = 0; now < 1000; now += 37) {
            const body = petBody({ ...FRAME, view: { ...FRAME.view, pose: "walk" } }, now);
            expect(body.top + body.height).toBeLessThanOrEqual(FRAME.y);
        }
    });
});
