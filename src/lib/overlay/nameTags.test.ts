import { describe, expect, it } from "vitest";

import { NameTags } from "./nameTags";
import type { PetFrame } from "./motion";

const FRAME: PetFrame = {
    view: { id: 1, species: "rabbit", name: "솜이", nameVisible: false, topHeight: 120, x: 100, y: 200, size: 80, furColor: 0xffffff, pattern: "solid", facing: 1, pose: "idle", outro: false, speech: null },
    x: 100, y: 200, scaleX: 1,
};

describe("NameTags", () => {
    it("shows a name only after hovering and fades away after the cursor leaves", () => {
        const tags = new NameTags();
        expect(tags.visible([FRAME], 0)).toEqual([]);
        expect(tags.visible([{ ...FRAME, view: { ...FRAME.view, nameVisible: true } }], 100)[0].opacity).toBe(1);
        expect(tags.visible([FRAME], 900)[0].opacity).toBeCloseTo(0.4);
        expect(tags.visible([FRAME], 1001)).toEqual([]);
    });

    it("immediately removes a forgotten name or a pet that leaves the monitor", () => {
        const tags = new NameTags();
        const hovered = { ...FRAME, view: { ...FRAME.view, nameVisible: true } };
        tags.visible([hovered], 0);
        expect(tags.visible([{ ...FRAME, view: { ...FRAME.view, name: null } }], 10)).toEqual([]);
        expect(tags.visible([FRAME], 20)).toEqual([]);
        tags.visible([hovered], 30);
        expect(tags.visible([], 40)).toEqual([]);
        expect(tags.visible([FRAME], 50)).toEqual([]);
    });

    it("uses the latest name without restarting the pet animation", () => {
        const tags = new NameTags();
        tags.visible([{ ...FRAME, view: { ...FRAME.view, nameVisible: true } }], 0);
        const renamed = { ...FRAME, view: { ...FRAME.view, name: "모찌" } };
        expect(tags.visible([renamed], 100)[0].frame.view.name).toBe("모찌");
    });
});
