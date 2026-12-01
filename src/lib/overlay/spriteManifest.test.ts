import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

import malteseManifest from "../../../public/sprites/maltese/sprite.json";
import rabbitManifest from "../../../public/sprites/rabbit/sprite.json";
import { cellOrigin, frameAt, parseManifest, PET_SPECIES, spriteManifestUrl } from "./spriteManifest";
import type { PetPose, PetSpecies } from "../../types/overlay";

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

// 시뮬레이션이 자세를 유지하는 시간. src-tauri/src/pet/model/config.rs 의 SimConfig 기본값과 같다.
// 그림의 칸 수나 fps를 바꾸면 이 값들과 SimConfig를 함께 고친다.
// 잔동작은 fidget_seconds 동안, 찔려서 뛰는 동작은 poked_seconds 동안, 웅크리기와 착지는 crouch_seconds, land_seconds 동안 유지한다.
const FIDGET_POSES = ["look", "sniff", "groom"] as const;
const FIDGET_SECONDS = 4;
const ONE_SHOT_SECONDS: [PetPose, number][] = [
    ["poked", 3.25],
    ["crouch", 0.75],
    ["land", 0.75],
];
// 앉거나 누워 쉬는 시간은 lounge_time.min 이상이다. 앉거나 눕는 intro가 이보다 충분히 짧아야 한다.
const LOUNGE_POSES = ["doze", "sleep", "roll"] as const;
const LOUNGE_MIN_SECONDS = 8;
// 걷기와 달리기는 모든 종이 한 주기에 토끼 몸 가로폭(body_size)의 *_stride_ratio배를 *_cycle_seconds 동안 나아가는 속도로 움직인다.
// 이 값들은 기준 종(토끼)의 그림에서 왔으므로, 토끼는 그림이 그려진 빠르기(ART_FPS)로 재생되고 한 주기 칸 수도 cycle_seconds x ART_FPS와 같다.
// stepRatio는 자기 몸 가로폭 대비이므로, 몸이 큰 종은 같은 속도에서 칸을 천천히 넘긴다.
// ART_FPS는 걷기와 달리기 그림이 그려진 빠르기다. 토끼(sprite flow 시트)는 8fps로 그린 칸이고, 말티즈(ComfyUI 영상에서 뽑은 시트)는 16fps 영상의 이어진 장이다.
const ART_FPS: Record<PetSpecies, number> = { rabbit: 8, maltese: 16 };
// 기준 종이 아닌 종은 공통 속도에서 그려진 빠르기의 이 범위 안으로 재생돼야 한다. 벗어나면 stepRatio를 몸 크기에 맞추지 않은 것이다.
// 걷기는 그림에서 잰 한 칸당 발 이동을 적어 발이 미끄러지지 않게 한다(말티즈 약 13fps).
// 영상에서 뽑은 달리기는 제자리 뜀박질이라 한 번에 뛰는 거리를 정해 준 것인데, 말티즈는 1초에 두 번 뛰도록 정해 그려진 것보다 조금 빠르다(18fps).
const PLAYBACK_RANGE = { slowest: 0.5, fastest: 1.25 };
const REFERENCE_SPECIES: PetSpecies = "rabbit";
// 종마다 몸 가로폭이 body_size의 몇 배인지. src-tauri/src/pet/model/species.rs의 size_ratio와 같아야 한다.
const SIZE_RATIOS: Record<PetSpecies, number> = { rabbit: 1, maltese: 1.5 };
const STRIDES: Partial<Record<PetPose, { ratio: number; seconds: number }>> = {
    walk: { ratio: 0.816, seconds: 2.125 },
    run: { ratio: 7.2, seconds: 2 },
};
// 마무리 동작(outro)은 *_outro_seconds 동안 유지한다.
const OUTRO_SECONDS: Partial<Record<PetPose, number>> = {
    petted: 0.5,
    doze: 1.5,
    sleep: 2,
    roll: 0.75,
};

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

    it("draws the fidget, lounge and poked poses like idle when the art has none", () => {
        const manifest = parseManifest(VALID);
        for (const pose of [...FIDGET_POSES, ...LOUNGE_POSES, "poked", "crouch", "land"] as const) {
            expect(manifest.poses[pose]).toEqual(manifest.poses.idle);
        }
        expect(manifest.poses.jump).toEqual(manifest.poses.fall);
        expect(manifest.poses.run).toEqual(manifest.poses.walk);
        const poses = { ...VALID.poses, sniff: { sheet: "main", frames: [4, 5], fps: 4 } };
        expect(parseManifest({ ...VALID, poses }).poses.sniff).toMatchObject({ frames: [4, 5] });
    });

    it("reads outro frames and has none by default", () => {
        expect(parseManifest(VALID).poses.idle.outro).toEqual([]);
        const poses = { ...VALID.poses, sleep: { sheet: "main", intro: [0], frames: [1], outro: [2, 3], fps: 4 } };
        expect(parseManifest({ ...VALID, poses }).poses.sleep).toMatchObject({ intro: [0], frames: [1], outro: [2, 3] });
    });

    it("rejects outro frames outside the sheet or without fps", () => {
        const outside = { ...VALID.poses, sleep: { sheet: "main", frames: [1], outro: [9], fps: 4 } };
        expect(() => parseManifest({ ...VALID, poses: outside })).toThrow(/poses.sleep.outro\[0\]/);
        const untimed = { ...VALID.poses, sleep: { sheet: "main", frames: [4, 5], outro: [6], stepRatio: 0.25 } };
        expect(() => parseManifest({ ...VALID, poses: untimed })).toThrow(/poses.sleep.outro 는 시간으로/);
    });

    it("rejects intro frames outside the sheet", () => {
        const poses = { ...VALID.poses, idle: { sheet: "main", frames: [0, 1], intro: [9], fps: 4 } };
        expect(() => parseManifest({ ...VALID, poses })).toThrow(/poses.idle.intro\[0\]/);
    });

    it("reads several drawings of one pose and keeps the first as the pose's own", () => {
        const front = { sheet: "main", frames: [4, 5], fps: 4 };
        const hind = { sheet: "main", frames: [6, 7], fps: 4 };
        const manifest = parseManifest({ ...VALID, poses: { ...VALID.poses, groom: [front, hind] } });
        expect(manifest.variants.groom.map((animation) => animation.frames)).toEqual([[4, 5], [6, 7]]);
        expect(manifest.poses.groom).toBe(manifest.variants.groom[0]);
        // 그림이 한 벌인 자세도 같은 꼴로 읽힌다. 그림이 없는 자세는 대신 그리는 자세의 것을 쓴다.
        expect(manifest.variants.idle).toEqual([manifest.poses.idle]);
        expect(manifest.variants.sniff).toBe(manifest.variants.idle);
    });

    it("rejects an empty list of drawings and says which drawing breaks the contract", () => {
        expect(() => parseManifest({ ...VALID, poses: { ...VALID.poses, groom: [] } })).toThrow(/poses.groom 는 애니메이션 하나이거나/);
        const poses = { ...VALID.poses, groom: [{ sheet: "main", frames: [4], fps: 4 }, { sheet: "main", frames: [9] }] };
        expect(() => parseManifest({ ...VALID, poses })).toThrow(/poses.groom\[1\].frames\[0\]/);
    });

    it("assumes the art faces right unless told otherwise", () => {
        expect(parseManifest(VALID).facing).toBe("right");
        expect(parseManifest(PER_SHEET).facing).toBe("left");
        expect(() => parseManifest({ ...VALID, facing: "up" })).toThrow(/facing/);
    });
});

// 앱에 들어 있는 종별 그림 설정. 시뮬레이션은 종마다 그림이 있는 동작만 고른다(src-tauri의 Species).
const BUNDLED: Record<PetSpecies, Record<string, unknown>> = {
    rabbit: rabbitManifest,
    maltese: malteseManifest,
};

describe.each(PET_SPECIES)("bundled %s sprites", (species) => {
    const raw = BUNDLED[species];
    const manifest = parseManifest(raw);
    // 설정에 직접 적은 자세. 적지 않은 자세는 대신 그리는 자세를 쓰고, 시뮬레이션도 그 동작을 고르지 않는다.
    const drawn = (pose: PetPose) => Object.prototype.hasOwnProperty.call(raw.poses, pose);
    // 자세마다 그림이 여러 벌일 수 있다(말티즈의 귀 긁기). 길이와 발 위치는 벌마다 모두 맞아야 한다.
    const drawings = (pose: PetPose) => manifest.variants[pose].map((animation, index) => ({ animation, label: `${pose}[${index}]` }));

    it("live in the species folder the overlay reads", () => {
        expect(spriteManifestUrl(species)).toBe(`/sprites/${species}/sprite.json`);
        expect(manifest.bodyWidth).toBeGreaterThan(0);
    });

    it("declare the cell size their images were cut to", () => {
        for (const [name, sheet] of Object.entries(manifest.sheets)) {
            const size = pngSize(resolve(SPRITES_DIR, species, sheet.url));
            expect({ name, ...size }).toEqual({ name, width: sheet.columns * sheet.cellWidth, height: sheet.rows * sheet.cellHeight });
        }
    });

    it("put the feet inside the cell", () => {
        for (const animation of Object.values(manifest.variants).flat()) {
            const sheet = manifest.sheets[animation.sheet];
            expect(animation.anchorX).toBeLessThan(sheet.cellWidth);
            expect(animation.anchorY).toBeLessThan(sheet.cellHeight);
        }
    });

    it("play each one-shot move exactly as long as the simulation holds it", () => {
        const expected: [PetPose, number][] = [...FIDGET_POSES.map((pose): [PetPose, number] => [pose, FIDGET_SECONDS]), ...ONE_SHOT_SECONDS];
        for (const [pose, length] of expected.filter(([pose]) => drawn(pose))) {
            for (const { animation, label } of drawings(pose)) {
                const seconds = (animation.intro.length + animation.frames.length) / (animation.fps ?? Number.NaN);
                expect({ label, seconds }).toEqual({ label, seconds: length });
            }
        }
    });

    it("step at the pace the simulation moves, so the feet do not slide", () => {
        for (const [pose, stride] of Object.entries(STRIDES) as [PetPose, { ratio: number; seconds: number }][]) {
            // 걷기와 달리기는 그림이 한 벌이다. 벌마다 걸음 폭이 다르면 이 검사를 벌마다 하도록 고친다.
            expect({ pose, drawings: manifest.variants[pose].length }).toEqual({ pose, drawings: 1 });
            const animation = manifest.poses[pose];
            const artFps = ART_FPS[species];
            if (species === REFERENCE_SPECIES) {
                const stepRatio = Number((stride.ratio / (stride.seconds * artFps)).toFixed(6));
                expect({ pose, stepRatio: animation.stepRatio }).toEqual({ pose, stepRatio });
                expect({ pose, seconds: animation.frames.length / artFps }).toEqual({ pose, seconds: stride.seconds });
            }
            // 같은 속도에서 한 칸을 넘기는 빠르기. 그려진 빠르기에서 PLAYBACK_RANGE 밖이면 stepRatio를 몸 크기에 맞추지 않은 것이다.
            const fps = stride.ratio / stride.seconds / ((animation.stepRatio ?? Number.NaN) * SIZE_RATIOS[species]);
            expect({ pose, fps: Number(fps.toFixed(6)) <= artFps * PLAYBACK_RANGE.fastest && fps >= artFps * PLAYBACK_RANGE.slowest }).toEqual({ pose, fps: true });
        }
    });

    it("play each outro exactly as long as the simulation holds it", () => {
        for (const [pose, expected] of (Object.entries(OUTRO_SECONDS) as [PetPose, number][]).filter(([pose]) => drawn(pose))) {
            for (const { animation, label } of drawings(pose)) {
                const seconds = animation.outro.length / (animation.fps ?? Number.NaN);
                expect({ label, seconds }).toEqual({ label, seconds: expected });
            }
        }
    });

    it("settle down well within the shortest lounge", () => {
        for (const pose of LOUNGE_POSES.filter(drawn)) {
            for (const { animation } of drawings(pose)) {
                const seconds = animation.intro.length / (animation.fps ?? Number.NaN);
                expect(seconds).toBeLessThan(LOUNGE_MIN_SECONDS / 2);
            }
        }
    });
});

describe("bundled sprite species", () => {
    it("draw every move a rabbit makes, while a maltese has every move but rolling over", () => {
        const optional: PetPose[] = ["run", "petted", ...FIDGET_POSES, ...LOUNGE_POSES, "poked", "crouch", "jump", "land"];
        const listed = (species: PetSpecies) => optional.filter((pose) => Object.prototype.hasOwnProperty.call(BUNDLED[species].poses, pose));
        expect(listed("rabbit")).toEqual(optional);
        // src-tauri/src/pet/model/species.rs: 말티즈는 뒹굴기 그림이 없어 뒹굴지 않는다(강아지에는 넣지 않기로 했다). 나머지는 모두 제 그림으로 그린다.
        expect(listed("maltese")).toEqual(optional.filter((pose) => pose !== "roll"));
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

    it("plays the outro once while ending and then holds its last frame", () => {
        const withOutro = { frames: [5, 6, 7], outro: [3, 2], fps: 4 };
        const shown = [0, 0.25, 0.5, 2].map((outroSeconds) => frameAt(withOutro, 10, 0, 40, outroSeconds));
        expect(shown).toEqual([3, 2, 2, 2]);
        expect(frameAt(withOutro, 0.25, 0, 40, null)).toBe(6);
    });

    it("keeps looping while ending when there is no outro", () => {
        expect(frameAt(timed, 0.25, 0, 40, 0)).toBe(11);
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
