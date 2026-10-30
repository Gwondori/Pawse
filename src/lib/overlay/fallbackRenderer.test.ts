import { describe, expect, it } from "vitest";

import { rabbitBody } from "./fallbackRenderer";
import type { RabbitFrame } from "./motion";

const FRAME: RabbitFrame = {
    view: { id: 1, x: 100, y: 200, size: 20, furColor: 0xf2efea, pattern: "solid", facing: 1, pose: "idle", baby: false },
    x: 100,
    y: 200,
    scaleX: 1,
};

describe("rabbitBody", () => {
    it("puts the feet at the bottom center", () => {
        expect(rabbitBody(FRAME, 0)).toEqual({ left: 90, top: 180, width: 20, height: 20 });
    });

    it("uses the interpolated position rather than the snapshot one", () => {
        const body = rabbitBody({ ...FRAME, x: 104 }, 0);
        expect(body.left).toBe(94);
    });

    it("stretches a falling rabbit vertically", () => {
        const body = rabbitBody({ ...FRAME, view: { ...FRAME.view, pose: "fall" } }, 0);
        expect(body.height).toBeGreaterThan(FRAME.view.size);
        expect(body.top + body.height).toBeCloseTo(FRAME.y);
    });

    it("stretches a held rabbit more than a falling one", () => {
        const held = rabbitBody({ ...FRAME, view: { ...FRAME.view, pose: "held" } }, 0);
        const fall = rabbitBody({ ...FRAME, view: { ...FRAME.view, pose: "fall" } }, 0);
        expect(held.height).toBeGreaterThan(fall.height);
        expect(held.top + held.height).toBeCloseTo(FRAME.y);
    });

    it("never sinks a walking rabbit below its feet", () => {
        for (let now = 0; now < 1000; now += 37) {
            const body = rabbitBody({ ...FRAME, view: { ...FRAME.view, pose: "walk" } }, now);
            expect(body.top + body.height).toBeLessThanOrEqual(FRAME.y);
        }
    });
});
