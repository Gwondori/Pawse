import { describe, expect, it } from "vitest";

import { hasRiveSignature } from "./riveContract";

describe("hasRiveSignature", () => {
    it("accepts a rive header", () => {
        expect(hasRiveSignature(new TextEncoder().encode("RIVE\u0007\u0000"))).toBe(true);
    });

    it("rejects an html fallback page", () => {
        expect(hasRiveSignature(new TextEncoder().encode("<!doctype html>"))).toBe(false);
    });

    it("rejects an empty response", () => {
        expect(hasRiveSignature(new Uint8Array())).toBe(false);
    });
});
