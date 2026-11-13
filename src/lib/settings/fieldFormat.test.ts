import { describe, expect, it } from "vitest";

import { displayDecimals, formatValue, fromDisplay, isChanged, toDisplay } from "./fieldFormat";

const chance = { unit: "percent" as const, step: 0.01 };
const seconds = { unit: "seconds" as const, step: 0.5 };
const locked = { unit: "seconds" as const, step: 0.001 };
const count = { unit: "pets" as const, step: 1 };
const minutes = { unit: "minutes" as const, step: 30 };

describe("fieldFormat", () => {
    it("shows chances as whole percents", () => {
        expect(displayDecimals(chance)).toBe(0);
        expect(toDisplay(chance, 0.15)).toBe(15);
        expect(toDisplay(chance, 0.29)).toBe(29);
        expect(fromDisplay(chance, 30)).toBe(0.3);
    });

    it("keeps the decimals of the step", () => {
        expect(displayDecimals(seconds)).toBe(1);
        expect(displayDecimals(locked)).toBe(3);
        expect(displayDecimals(count)).toBe(0);
        expect(displayDecimals({ unit: "bodyRatio", step: 1e-7 })).toBe(7);
        expect(toDisplay(locked, 2.125)).toBe(2.125);
    });

    it("shows minutes for values stored in seconds", () => {
        expect(displayDecimals(minutes)).toBe(1);
        expect(toDisplay(minutes, 600)).toBe(10);
        expect(toDisplay(minutes, 90)).toBe(1.5);
        expect(fromDisplay(minutes, 2.5)).toBe(150);
        expect(formatValue(minutes, 180)).toBe("3 분");
    });

    it("treats tiny differences from the default as unchanged", () => {
        expect(isChanged({ value: 0.3, defaultValue: 0.1 + 0.2 })).toBe(false);
        expect(isChanged({ value: 0.31, defaultValue: 0.3 })).toBe(true);
    });

    it("formats values with their unit", () => {
        expect(formatValue(chance, 0.3)).toBe("30%");
        expect(formatValue(seconds, 2)).toBe("2 초");
        expect(formatValue(count, 1)).toBe("1 마리");
    });
});
