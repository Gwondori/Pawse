import type { RabbitPose } from "../../types/overlay";

// docs/sprite-contract.md 에 정리한 스프라이트 에셋 계약.

export const SPRITE_BASE_URL = "/sprites/";
export const SPRITE_MANIFEST_URL = `${SPRITE_BASE_URL}sprite.json`;

const POSES: RabbitPose[] = ["idle", "walk", "fall", "held"];

export interface SpriteSheetInfo {
    // SPRITE_BASE_URL 기준 경로.
    url: string;
    columns: number;
    rows: number;
}

// 한 자세의 애니메이션. fps가 있으면 시간에 따라, stepRatio가 있으면 이동 거리에 따라 프레임을 넘긴다.
export interface SpriteAnimation {
    sheet: string;
    // 시트 안 칸 번호(왼쪽 위부터 행 순서) 목록. 이 순서로 반복한다.
    frames: number[];
    fps?: number;
    // 프레임 하나를 넘길 때까지 이동하는 거리(몸 가로폭 대비). 걷기에 쓰면 발이 미끄러져 보이지 않는다.
    stepRatio?: number;
}

export interface SpriteManifest {
    cellWidth: number;
    cellHeight: number;
    // 칸 안에서 발 중앙의 위치(px).
    anchorX: number;
    anchorY: number;
    // RabbitView.size(몸 가로폭)에 대응하는 칸 안의 몸 가로폭(px).
    bodyWidth: number;
    sheets: Record<string, SpriteSheetInfo>;
    poses: Record<RabbitPose, SpriteAnimation>;
}

// JSON 값을 검사해 SpriteManifest로 바꾼다. 계약을 어기면 이유를 담아 예외를 던진다.
export function parseManifest(raw: unknown): SpriteManifest {
    const root = record(raw, "sprite.json");
    const sheetsRaw = record(root.sheets, "sheets");
    const sheets: Record<string, SpriteSheetInfo> = {};
    for (const [name, value] of Object.entries(sheetsRaw)) {
        const sheet = record(value, `sheets.${name}`);
        sheets[name] = {
            url: text(sheet.url, `sheets.${name}.url`),
            columns: positiveInteger(sheet.columns, `sheets.${name}.columns`),
            rows: positiveInteger(sheet.rows, `sheets.${name}.rows`),
        };
    }

    const posesRaw = record(root.poses, "poses");
    const poses = {} as Record<RabbitPose, SpriteAnimation>;
    for (const pose of POSES) {
        poses[pose] = parseAnimation(posesRaw[pose], `poses.${pose}`, sheets);
    }

    return {
        cellWidth: positiveNumber(root.cellWidth, "cellWidth"),
        cellHeight: positiveNumber(root.cellHeight, "cellHeight"),
        anchorX: positiveNumber(root.anchorX, "anchorX"),
        anchorY: positiveNumber(root.anchorY, "anchorY"),
        bodyWidth: positiveNumber(root.bodyWidth, "bodyWidth"),
        sheets,
        poses,
    };
}

function parseAnimation(raw: unknown, where: string, sheets: Record<string, SpriteSheetInfo>): SpriteAnimation {
    const animation = record(raw, where);
    const sheetName = text(animation.sheet, `${where}.sheet`);
    const sheet = sheets[sheetName];
    if (!sheet) {
        throw contractError(`${where}.sheet 의 시트 "${sheetName}" 가 sheets에 없다`);
    }
    if (!Array.isArray(animation.frames) || animation.frames.length === 0) {
        throw contractError(`${where}.frames 는 비어 있지 않은 배열이어야 한다`);
    }
    const cellCount = sheet.columns * sheet.rows;
    const frames = animation.frames.map((frame, index) => {
        const cell = nonNegativeInteger(frame, `${where}.frames[${index}]`);
        if (cell >= cellCount) {
            throw contractError(`${where}.frames[${index}] (${cell}) 가 시트 칸 수(${cellCount})를 넘는다`);
        }
        return cell;
    });
    const fps = animation.fps === undefined ? undefined : positiveNumber(animation.fps, `${where}.fps`);
    const stepRatio = animation.stepRatio === undefined ? undefined : positiveNumber(animation.stepRatio, `${where}.stepRatio`);
    if (frames.length > 1 && fps === undefined && stepRatio === undefined) {
        throw contractError(`${where} 는 프레임이 여러 개이므로 fps나 stepRatio가 있어야 한다`);
    }
    return { sheet: sheetName, frames, fps, stepRatio };
}

// 지금 그릴 칸 번호를 고른다. seconds는 애니메이션 경과 시간, distance는 걸어서 이동한 거리, size는 몸 가로폭이다.
export function frameAt(animation: SpriteAnimation, seconds: number, distance: number, size: number): number {
    const count = animation.frames.length;
    let step = 0;
    if (animation.stepRatio !== undefined && size > 0) {
        step = Math.floor(distance / (animation.stepRatio * size));
    } else if (animation.fps !== undefined) {
        step = Math.floor(seconds * animation.fps);
    }
    return animation.frames[((step % count) + count) % count];
}

// 칸 번호의 시트 안 좌상단 좌표(px)를 구한다.
export function cellOrigin(cell: number, sheet: SpriteSheetInfo, manifest: SpriteManifest): { sx: number; sy: number } {
    return {
        sx: (cell % sheet.columns) * manifest.cellWidth,
        sy: Math.floor(cell / sheet.columns) * manifest.cellHeight,
    };
}

function contractError(message: string): Error {
    return new Error(`스프라이트 계약 위반: ${message}`);
}

function record(value: unknown, where: string): Record<string, unknown> {
    if (typeof value !== "object" || value === null || Array.isArray(value)) {
        throw contractError(`${where} 는 객체여야 한다`);
    }
    return value as Record<string, unknown>;
}

function text(value: unknown, where: string): string {
    if (typeof value !== "string" || value.length === 0) {
        throw contractError(`${where} 는 비어 있지 않은 문자열이어야 한다`);
    }
    return value;
}

function positiveNumber(value: unknown, where: string): number {
    if (typeof value !== "number" || !Number.isFinite(value) || value <= 0) {
        throw contractError(`${where} 는 0보다 큰 숫자여야 한다`);
    }
    return value;
}

function positiveInteger(value: unknown, where: string): number {
    const number = positiveNumber(value, where);
    if (!Number.isInteger(number)) {
        throw contractError(`${where} 는 정수여야 한다`);
    }
    return number;
}

function nonNegativeInteger(value: unknown, where: string): number {
    if (typeof value !== "number" || !Number.isInteger(value) || value < 0) {
        throw contractError(`${where} 는 0 이상의 정수여야 한다`);
    }
    return value;
}
