import { describe, expect, it } from "vitest";

import { MotionTracker, TURN_MS } from "./motion";
import type { PetView } from "../../types/overlay";

const BASE: PetView = { id: 1, name: null, nameVisible: false, topHeight: 60, species: "rabbit", x: 100, y: 200, size: 40, furColor: 0x9a6b47, pattern: "solid", facing: 1, pose: "walk", outro: false, speech: null };

describe("MotionTracker", () => {
    it("shows a new pet exactly where it is", () => {
        const tracker = new MotionTracker();
        tracker.update([BASE], 0);
        expect(tracker.sample(0)[0]).toMatchObject({ x: 100, y: 200, scaleX: 1 });
        expect(tracker.isSettled(0)).toBe(true);
    });

    it("interpolates between snapshots", () => {
        const tracker = new MotionTracker();
        tracker.update([BASE], 0);
        tracker.update([{ ...BASE, x: 110 }], 16);
        expect(tracker.sample(24)[0].x).toBeCloseTo(105);
        expect(tracker.sample(40)[0].x).toBe(110);
        expect(tracker.isSettled(40)).toBe(true);
    });

    it("snaps on a long jump", () => {
        const tracker = new MotionTracker();
        tracker.update([BASE], 0);
        tracker.update([{ ...BASE, x: 900 }], 16);
        expect(tracker.sample(16)[0].x).toBe(900);
    });

    it("turns through zero scale", () => {
        const tracker = new MotionTracker();
        tracker.update([BASE], 0);
        tracker.update([{ ...BASE, facing: -1 }], 16);
        expect(tracker.sample(16 + TURN_MS / 2)[0].scaleX).toBeCloseTo(0);
        expect(tracker.sample(16 + TURN_MS)[0].scaleX).toBe(-1);
        expect(tracker.isSettled(16 + TURN_MS / 2)).toBe(false);
    });

    it("drops pets that left the snapshot", () => {
        const tracker = new MotionTracker();
        tracker.update([BASE], 0);
        tracker.update([], 16);
        expect(tracker.sample(16)).toEqual([]);
    });
});
