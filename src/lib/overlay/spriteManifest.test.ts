import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

import bundledManifest from "../../../public/sprites/sprite.json";
import { cellOrigin, frameAt, parseManifest } from "./spriteManifest";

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

// 시트마다 칸 크기와 발 위치가 다른 설정. 최상위 값은 없다.
const PER_SHEET = {
    bodyWidth: 90,
    facing: "left",
    sheets: {
        stand: { url: "stand.png", columns: 4, rows: 2, cellWidth: 120, cellHeight: 90, anchorX: 60, anchorY: 85 },
        jump: { url: "jump.png", columns: 8, rows: 4, cellWidth: 100, cellHeight: 140, anchorX: 50, anchorY: 130 },
    },
    poses: {
        idle: { sheet: "stand", frames: [0, 1], fps: 4 },
        walk: { sheet: "stand", frames: [4, 5, 6, 7], stepRatio: 0.25 },
        fall: { sheet: "jump", frames: [17], anchorY: 100 },
        held: { sheet: "stand", frames: [3] },
    },
};

const SPRITES_DIR = resolve(__dirname, "../../../public/sprites");

// 잔동작 자세. 시뮬레이션은 잔동작을 SimConfig::fidget_seconds(src-tauri/src/pet/model/config.rs) 동안 유지한다.
// 잔동작 그림의 칸 수나 fps를 바꾸면 이 값과 fidget_seconds를 함께 고친다.
const FIDGET_POSES = ["look", "sniff", "groom"] as const;
const FIDGET_SECONDS = 4;

// PNG 파일의 크기. 시그니처(8바이트) 다음에 오는 IHDR 청크에 너비와 높이가 있다.
function pngSize(path: string): { width: number; height: number } {
    const data = readFileSync(path);
    return { width: data.readUInt32BE(16), height: data.readUInt32BE(20) };
}

describe("parseManifest", () => {
    it("accepts a manifest that follows the contract", () => {
        const manifest = parseManifest(VALID);
        expect(manifest.poses.walk.stepRatio).toBe(0.25);
        expect(manifest.sheets.main.columns).toBe(4);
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

    it("gives every sheet the top-level cell size and feet position by default", () => {
        const manifest = parseManifest(VALID);
        expect(manifest.sheets.main).toMatchObject({ cellWidth: 100, cellHeight: 80, anchorX: 50, anchorY: 70 });
        expect(manifest.poses.idle).toMatchObject({ anchorX: 50, anchorY: 70 });
    });

    it("takes the cell size and feet position of each sheet", () => {
        const manifest = parseManifest(PER_SHEET);
        expect(manifest.sheets.stand).toMatchObject({ cellWidth: 120, cellHeight: 90, anchorX: 60, anchorY: 85 });
        expect(manifest.sheets.jump).toMatchObject({ cellWidth: 100, cellHeight: 140, anchorX: 50, anchorY: 130 });
        expect(manifest.poses.walk).toMatchObject({ anchorX: 60, anchorY: 85 });
    });

    it("rejects a sheet whose cell size is given nowhere", () => {
        const { cellHeight: _cellHeight, ...stand } = PER_SHEET.sheets.stand;
        const sheets = { ...PER_SHEET.sheets, stand };
        expect(() => parseManifest({ ...PER_SHEET, sheets })).toThrow(/sheets.stand.cellHeight/);
    });

    it("lets an animation place the feet elsewhere in the cell", () => {
        const manifest = parseManifest(PER_SHEET);
        expect(manifest.poses.fall).toMatchObject({ anchorX: 50, anchorY: 100 });
    });

    it("draws the petted pose like idle when the art has none", () => {
        const manifest = parseManifest(VALID);
        expect(manifest.poses.petted).toEqual(manifest.poses.idle);
        const poses = { ...VALID.poses, petted: { sheet: "main", frames: [6], intro: [5], fps: 4 } };
        expect(parseManifest({ ...VALID, poses }).poses.petted).toMatchObject({ intro: [5], frames: [6] });
    });

    it("draws the fidget poses like idle when the art has none", () => {
        const manifest = parseManifest(VALID);
        for (const pose of FIDGET_POSES) {
            expect(manifest.poses[pose]).toEqual(manifest.poses.idle);
        }
        const poses = { ...VALID.poses, sniff: { sheet: "main", frames: [4, 5], fps: 4 } };
        expect(parseManifest({ ...VALID, poses }).poses.sniff).toMatchObject({ frames: [4, 5] });
    });

    it("rejects intro frames outside the sheet", () => {
        const poses = { ...VALID.poses, idle: { sheet: "main", frames: [0, 1], intro: [9], fps: 4 } };
        expect(() => parseManifest({ ...VALID, poses })).toThrow(/poses.idle.intro\[0\]/);
    });

    it("assumes the art faces right unless told otherwise", () => {
        expect(parseManifest(VALID).facing).toBe("right");
        expect(parseManifest(PER_SHEET).facing).toBe("left");
        expect(() => parseManifest({ ...VALID, facing: "up" })).toThrow(/facing/);
    });
});

describe("bundled sprites", () => {
    const manifest = parseManifest(bundledManifest);

    it("follow the contract", () => {
        expect(manifest.bodyWidth).toBeGreaterThan(0);
    });

    it("declare the cell size their images were cut to", () => {
        for (const [name, sheet] of Object.entries(manifest.sheets)) {
            const size = pngSize(resolve(SPRITES_DIR, sheet.url));
            expect({ name, ...size }).toEqual({ name, width: sheet.columns * sheet.cellWidth, height: sheet.rows * sheet.cellHeight });
        }
    });

    it("put the feet inside the cell", () => {
        for (const animation of Object.values(manifest.poses)) {
            const sheet = manifest.sheets[animation.sheet];
            expect(animation.anchorX).toBeLessThan(sheet.cellWidth);
            expect(animation.anchorY).toBeLessThan(sheet.cellHeight);
        }
    });

    it("play each fidget exactly as long as the simulation holds it", () => {
        for (const pose of FIDGET_POSES) {
            const animation = manifest.poses[pose];
            const seconds = (animation.intro.length + animation.frames.length) / (animation.fps ?? Number.NaN);
            expect({ pose, seconds }).toEqual({ pose, seconds: FIDGET_SECONDS });
        }
    });
});

describe("frameAt", () => {
    const timed = { frames: [10, 11, 12], fps: 4 };
    const stepped = { frames: [20, 21], stepRatio: 0.5 };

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
        expect(frameAt({ frames: [7] }, 3, 100, 40)).toBe(7);
    });

    it("plays the intro once and then loops the frames", () => {
        const withIntro = { intro: [1, 2], frames: [5, 6, 7], fps: 4 };
        const shown = [0, 0.25, 0.5, 0.75, 1, 1.25, 1.5].map((seconds) => frameAt(withIntro, seconds, 0, 40));
        expect(shown).toEqual([1, 2, 5, 6, 7, 5, 6]);
    });
});

describe("cellOrigin", () => {
    it("walks the sheet row by row", () => {
        const manifest = parseManifest(VALID);
        expect(cellOrigin(5, manifest.sheets.main)).toEqual({ sx: 100, sy: 80 });
    });

    it("uses the cell size of the sheet", () => {
        const manifest = parseManifest(PER_SHEET);
        expect(cellOrigin(17, manifest.sheets.jump)).toEqual({ sx: 100, sy: 280 });
    });
});
