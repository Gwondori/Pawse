import { describe, expect, it } from "vitest";

import { footBox, scaleAboutX } from "./layout";

describe("footBox", () => {
    it("puts the feet at the bottom center", () => {
        expect(footBox(100, 200, 40, 1.5)).toEqual({ minX: 80, minY: 140, maxX: 120, maxY: 200 });
    });
});

describe("scaleAboutX", () => {
    // x' = xx * x + yx * y + tx
    const apply = (m: { xx: number; yx: number; tx: number }, x: number, y: number) => m.xx * x + m.yx * y + m.tx;

    it("mirrors around the center line", () => {
        const matrix = { xx: 2, yx: 0, tx: 30 };
        scaleAboutX(matrix, 50, -1);
        expect(apply(matrix, 0, 0)).toBe(70);
        expect(apply(matrix, 10, 0)).toBe(50);
    });

    it("keeps the matrix when the scale is one", () => {
        const matrix = { xx: 2, yx: 0.5, tx: 30 };
        scaleAboutX(matrix, 50, 1);
        expect(matrix).toEqual({ xx: 2, yx: 0.5, tx: 30 });
    });
});
