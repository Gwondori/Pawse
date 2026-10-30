import { describe, expect, it } from "vitest";

import { cssColor, rgbParts } from "./color";

describe("color", () => {
    it("splits 0xRRGGBB into channels", () => {
        expect(rgbParts(0x9a6b47)).toEqual({ r: 0x9a, g: 0x6b, b: 0x47 });
    });

    it("darkens with a factor below one", () => {
        expect(cssColor(0x808080, 0.5)).toBe("rgb(64, 64, 64)");
    });

    it("clamps brightened channels", () => {
        expect(cssColor(0xf0f0f0, 2)).toBe("rgb(255, 255, 255)");
    });
});
