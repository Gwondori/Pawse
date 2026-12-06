import { describe, expect, it } from "vitest";

import type { PetFrame } from "./motion";
import { parseManifest } from "./spriteManifest";
import { SpriteStage } from "./spriteStage";
import type { PetPose, PetSpecies } from "../../types/overlay";

const MANIFEST = parseManifest({
    bodyWidth: 100,
    facing: "left",
    sheets: {
        stand: { url: "stand.png", columns: 4, rows: 1, cellWidth: 120, cellHeight: 90, anchorX: 60, anchorY: 85 },
        jump: { url: "jump.png", columns: 2, rows: 1, cellWidth: 100, cellHeight: 140, anchorX: 50, anchorY: 130 },
    },
    poses: {
        idle: { sheet: "stand", frames: [0, 1, 2], fps: 10 },
        walk: { sheet: "stand", frames: [2, 3], stepRatio: 0.1 },
        fall: { sheet: "jump", frames: [1], anchorY: 100 },
        held: { sheet: "stand", frames: [3] },
        sleep: { sheet: "stand", frames: [1], outro: [2, 3], fps: 10 },
        run: { sheet: "stand", frames: [0, 1], stepRatio: 0.5 },
        // 같은 자세를 달리 그린 두 벌.
        groom: [
            { sheet: "stand", frames: [0, 1], fps: 10 },
            { sheet: "jump", frames: [1, 0], fps: 10 },
        ],
    },
});
const IMAGES = new Map<string, CanvasImageSource>([
    ["stand", {} as CanvasImageSource],
    ["jump", {} as CanvasImageSource],
]);
const SIZE = 50;

interface DrawCall {
    transform: number[];
    image: number[];
}

// 그리기 호출만 기록하는 가짜 캔버스. drawImage 호출 때의 변환 행렬도 함께 남긴다.
function fakeStage(pick?: (count: number) => number): { stage: SpriteStage; draws: DrawCall[] } {
    const draws: DrawCall[] = [];
    let transform = [1, 0, 0, 1, 0, 0];
    const context = {
        canvas: { width: 800, height: 600 },
        imageSmoothingQuality: "low",
        setTransform: (...values: number[]) => {
            transform = values;
        },
        clearRect: () => {},
        drawImage: (_image: unknown, ...values: number[]) => {
            draws.push({ transform, image: values });
        },
    };
    const art = new Map([["rabbit" as PetSpecies, { manifest: MANIFEST, images: IMAGES }]]);
    return { stage: new SpriteStage(context as unknown as CanvasRenderingContext2D, art, pick), draws };
}

function pet(pose: PetPose, x = 100, scaleX = 1, outro = false, species: PetSpecies = "rabbit", id = 1): PetFrame {
    return {
        view: { id, name: null, nameVisible: false, topHeight: 60, species, x, y: 300, size: SIZE, furColor: 0xffffff, pattern: "solid", facing: scaleX, pose, outro, speech: null },
        x,
        y: 300,
        scaleX,
    };
}

function last<T>(items: T[]): T {
    return items[items.length - 1];
}

// 마지막으로 그린 칸의 시트 안 x 좌표.
function lastCellX(draws: DrawCall[]): number {
    return last(draws).image[0];
}

describe("SpriteStage", () => {
    it("draws only the species it has art for and leaves the rest to the fallback", () => {
        const { stage, draws } = fakeStage();
        expect(stage.covers("rabbit")).toBe(true);
        expect(stage.covers("maltese")).toBe(false);
        stage.draw([pet("idle", 100, 1, false, "maltese", 2), pet("idle", 200, 1, false, "rabbit", 1)], 1, 0);
        expect(draws).toHaveLength(1);
        expect(last(draws).transform[4]).toBe(200);
        stage.draw([pet("idle", 100, 1, false, "maltese", 2)], 1, 0);
        expect(stage.hasActors()).toBe(false);
    });

    it("mirrors art that faces left so the pet looks the way it is going", () => {
        const { stage, draws } = fakeStage();
        stage.draw([pet("idle", 100, 1)], 2, 0);
        expect(last(draws).transform[0]).toBe(-1);
        stage.draw([pet("idle", 100, -1)], 2, 0);
        expect(last(draws).transform[0]).toBe(1);
        expect(last(draws).transform.slice(4)).toEqual([200, 600]);
    });

    it("cuts the cell of its own sheet and puts the animation's feet point on the pet", () => {
        const { stage, draws } = fakeStage();
        stage.draw([pet("fall")], 1, 0);
        expect(last(draws).image).toEqual([100, 0, 100, 140, -50, -100, 100, 140]);
        stage.draw([pet("held")], 1, 0);
        expect(last(draws).image).toEqual([360, 0, 120, 90, -60, -85, 120, 90]);
    });

    it("plays a timed animation from its first frame whenever the pose starts", () => {
        const { stage, draws } = fakeStage();
        stage.draw([pet("idle")], 1, 0);
        expect(lastCellX(draws)).toBe(0);
        stage.draw([pet("idle")], 1, 0.25);
        expect(lastCellX(draws)).toBe(240);
        stage.draw([pet("held")], 1, 0.1);
        stage.draw([pet("idle")], 1, 0.05);
        expect(lastCellX(draws)).toBe(0);
    });

    it("plays the outro once from the moment the pet starts getting up, then holds its last frame", () => {
        const { stage, draws } = fakeStage();
        stage.draw([pet("sleep")], 1, 0);
        stage.draw([pet("sleep")], 1, 5);
        expect(lastCellX(draws)).toBe(120);
        // 자세가 시작되고 한참 뒤에 마무리를 시작해도 outro 첫 칸부터 재생한다.
        stage.draw([pet("sleep", 100, 1, true)], 1, 0.05);
        expect(lastCellX(draws)).toBe(240);
        stage.draw([pet("sleep", 100, 1, true)], 1, 0.15);
        expect(lastCellX(draws)).toBe(360);
        stage.draw([pet("sleep", 100, 1, true)], 1, 1);
        expect(lastCellX(draws)).toBe(360);
        // 마무리가 끝나 같은 자세로 돌아오면 반복 칸을 다시 그린다.
        stage.draw([pet("sleep")], 1, 0.1);
        expect(lastCellX(draws)).toBe(120);
    });

    it("picks one drawing when a pose with several starts and keeps it until the pose ends", () => {
        const picks = [1, 0];
        const asked: number[] = [];
        const { stage, draws } = fakeStage((count) => {
            asked.push(count);
            return picks.shift() ?? 0;
        });
        // 그림이 한 벌인 자세는 고르지 않는다.
        stage.draw([pet("idle")], 1, 0);
        expect(asked).toEqual([]);
        // 둘째 벌(jump 시트)을 골랐으면 자세가 이어지는 동안 그 벌의 칸만 그린다.
        stage.draw([pet("groom")], 1, 0);
        expect(last(draws).image.slice(0, 4)).toEqual([100, 0, 100, 140]);
        stage.draw([pet("groom")], 1, 0.1);
        expect(last(draws).image.slice(0, 4)).toEqual([0, 0, 100, 140]);
        expect(asked).toEqual([2]);
        // 자세가 끝났다가 다시 시작되면 새로 고른다.
        stage.draw([pet("idle")], 1, 0.1);
        stage.draw([pet("groom")], 1, 0.1);
        expect(last(draws).image.slice(0, 4)).toEqual([0, 0, 120, 90]);
        expect(asked).toEqual([2, 2]);
    });

    it("counts walking distance from the start of each walk", () => {
        const { stage, draws } = fakeStage();
        stage.draw([pet("walk", 100)], 1, 0);
        expect(lastCellX(draws)).toBe(240);
        // 몸 가로폭 50의 0.1배인 5만큼 걸을 때마다 다음 칸으로 넘어간다.
        stage.draw([pet("walk", 106)], 1, 0.1);
        expect(lastCellX(draws)).toBe(360);
        stage.draw([pet("idle", 106)], 1, 0.1);
        stage.draw([pet("walk", 106)], 1, 0.1);
        expect(lastCellX(draws)).toBe(240);
    });

    it("counts distance for every pose that steps by distance, such as running", () => {
        const { stage, draws } = fakeStage();
        stage.draw([pet("run", 100)], 1, 0);
        expect(lastCellX(draws)).toBe(0);
        // 몸 가로폭 50의 0.5배인 25만큼 달릴 때마다 다음 칸으로 넘어간다.
        stage.draw([pet("run", 126)], 1, 0.1);
        expect(lastCellX(draws)).toBe(120);
    });
});
