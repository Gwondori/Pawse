import type { PetPose, PetSpecies } from "../../types/overlay";

// docs/sprite-contract.md 에 정리한 스프라이트 에셋 계약.

const SPRITE_BASE_URL = "/sprites/";
const MANIFEST_FILE = "sprite.json";

// 그림을 불러올 종. 종마다 public/sprites/<종>/ 폴더에 sprite.json과 시트가 있다.
export const PET_SPECIES: PetSpecies[] = ["rabbit", "maltese"];

// 종의 그림 폴더. sprite.json의 시트 url은 이 폴더 기준이다.
export function spriteFolderUrl(species: PetSpecies): string {
    return `${SPRITE_BASE_URL}${species}/`;
}

export function spriteManifestUrl(species: PetSpecies): string {
    return `${spriteFolderUrl(species)}${MANIFEST_FILE}`;
}

// 반드시 있어야 하는 자세.
const REQUIRED_POSES: PetPose[] = ["idle", "walk", "fall", "held"];
// 없어도 되는 자세와, 없을 때 대신 그릴 자세.
const OPTIONAL_POSES: Partial<Record<PetPose, PetPose>> = {
    run: "walk",
    petted: "idle",
    look: "idle",
    sniff: "idle",
    groom: "idle",
    doze: "idle",
    sleep: "idle",
    roll: "idle",
    poked: "idle",
    crouch: "idle",
    jump: "fall",
    land: "idle",
};

// 그림 속 동물이 바라보는 방향. 반대 방향은 코드가 좌우 반전으로 그린다.
export type ArtFacing = "left" | "right";
const FACINGS: ArtFacing[] = ["left", "right"];

export interface SpriteSheetInfo {
    // 종의 그림 폴더(spriteFolderUrl) 기준 경로.
    url: string;
    columns: number;
    rows: number;
    // 칸 하나의 크기(px).
    cellWidth: number;
    cellHeight: number;
    // 칸 안에서 발 중앙의 위치(px).
    anchorX: number;
    anchorY: number;
}

// 한 자세의 애니메이션. fps가 있으면 시간에 따라, stepRatio가 있으면 이동 거리에 따라 프레임을 넘긴다.
export interface SpriteAnimation {
    sheet: string;
    // 자세가 시작될 때 한 번만 재생하는 칸 번호 목록. 끝나면 frames를 반복한다.
    intro: number[];
    // 시트 안 칸 번호(왼쪽 위부터 행 순서) 목록. 이 순서로 반복한다.
    frames: number[];
    // 자세를 끝내는 마무리 동작(PetView.outro)에서 한 번 재생하는 칸 번호 목록. 다 재생하면 마지막 칸에 머문다.
    outro: number[];
    fps?: number;
    // 프레임 하나를 넘길 때까지 이동하는 거리(몸 가로폭 대비). 걷기에 쓰면 발이 미끄러져 보이지 않는다.
    stepRatio?: number;
    // 이 애니메이션을 그릴 때 개체의 발 위치에 맞추는 칸 안의 점(px). 따로 적지 않으면 시트의 발 위치이다.
    anchorX: number;
    anchorY: number;
}

export interface SpriteManifest {
    // PetView.size(몸 가로폭)에 대응하는 칸 안의 몸 가로폭(px). 모든 시트에 같은 배율로 그린다.
    bodyWidth: number;
    facing: ArtFacing;
    sheets: Record<string, SpriteSheetInfo>;
    // 자세마다 그릴 애니메이션. 그림이 여러 벌인 자세는 그 첫 번째 것이다.
    poses: Record<PetPose, SpriteAnimation>;
    // 자세마다 고를 수 있는 애니메이션 전부(하나 이상). 자세가 시작될 때마다 그중 하나를 골라 그 자세가 끝날 때까지 쓴다.
    variants: Record<PetPose, SpriteAnimation[]>;
}

// JSON 값을 검사해 SpriteManifest로 바꾼다. 계약을 어기면 이유를 담아 예외를 던진다.
export function parseManifest(raw: unknown): SpriteManifest {
    const root = record(raw, "sprite.json");
    const sheetsRaw = record(root.sheets, "sheets");
    const sheets: Record<string, SpriteSheetInfo> = {};
    for (const [name, value] of Object.entries(sheetsRaw)) {
        const where = `sheets.${name}`;
        const sheet = record(value, where);
        sheets[name] = {
            url: text(sheet.url, `${where}.url`),
            columns: positiveInteger(sheet.columns, `${where}.columns`),
            rows: positiveInteger(sheet.rows, `${where}.rows`),
            cellWidth: inherited(sheet, root, "cellWidth", where),
            cellHeight: inherited(sheet, root, "cellHeight", where),
            anchorX: inherited(sheet, root, "anchorX", where),
            anchorY: inherited(sheet, root, "anchorY", where),
        };
    }

    const posesRaw = record(root.poses, "poses");
    const variants = {} as Record<PetPose, SpriteAnimation[]>;
    for (const pose of REQUIRED_POSES) {
        variants[pose] = parseVariants(posesRaw[pose], `poses.${pose}`, sheets);
    }
    for (const [pose, fallback] of Object.entries(OPTIONAL_POSES) as [PetPose, PetPose][]) {
        variants[pose] = posesRaw[pose] === undefined ? variants[fallback] : parseVariants(posesRaw[pose], `poses.${pose}`, sheets);
    }
    const poses = {} as Record<PetPose, SpriteAnimation>;
    for (const [pose, animations] of Object.entries(variants) as [PetPose, SpriteAnimation[]][]) {
        poses[pose] = animations[0];
    }

    return {
        bodyWidth: positiveNumber(root.bodyWidth, "bodyWidth"),
        facing: root.facing === undefined ? "right" : oneOf(root.facing, FACINGS, "facing"),
        sheets,
        poses,
        variants,
    };
}

// 칸 크기와 발 위치는 시트마다 적는다. 모든 시트가 같으면 최상위에 한 번만 적어도 된다.
function inherited(sheet: Record<string, unknown>, root: Record<string, unknown>, key: string, where: string): number {
    const value = sheet[key] ?? root[key];
    if (typeof value !== "number" || !Number.isFinite(value) || value <= 0) {
        throw contractError(`${where}.${key} (시트에 없으면 최상위 ${key}) 는 0보다 큰 숫자여야 한다`);
    }
    return value;
}

// 자세의 값은 애니메이션 하나이거나, 같은 자세를 달리 그린 애니메이션의 배열이다(예: 앞발로 긁기와 뒷발로 긁기).
function parseVariants(raw: unknown, where: string, sheets: Record<string, SpriteSheetInfo>): SpriteAnimation[] {
    if (!Array.isArray(raw)) {
        return [parseAnimation(raw, where, sheets)];
    }
    if (raw.length === 0) {
        throw contractError(`${where} 는 애니메이션 하나이거나 비어 있지 않은 배열이어야 한다`);
    }
    return raw.map((item, index) => parseAnimation(item, `${where}[${index}]`, sheets));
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
    for (const key of ["intro", "outro"]) {
        if (animation[key] !== undefined && !Array.isArray(animation[key])) {
            throw contractError(`${where}.${key} 는 배열이어야 한다`);
        }
    }
    const intro = cells((animation.intro as unknown[] | undefined) ?? [], `${where}.intro`, sheet);
    const frames = cells(animation.frames, `${where}.frames`, sheet);
    const outro = cells((animation.outro as unknown[] | undefined) ?? [], `${where}.outro`, sheet);
    const fps = animation.fps === undefined ? undefined : positiveNumber(animation.fps, `${where}.fps`);
    const stepRatio = animation.stepRatio === undefined ? undefined : positiveNumber(animation.stepRatio, `${where}.stepRatio`);
    if (intro.length + frames.length + outro.length > 1 && fps === undefined && stepRatio === undefined) {
        throw contractError(`${where} 는 프레임이 여러 개이므로 fps나 stepRatio가 있어야 한다`);
    }
    // 마무리 동작은 제자리에서 하므로 시간으로만 넘길 수 있다.
    if (outro.length > 0 && fps === undefined) {
        throw contractError(`${where}.outro 는 시간으로 재생하므로 fps가 있어야 한다`);
    }
    return {
        sheet: sheetName,
        intro,
        frames,
        outro,
        fps,
        stepRatio,
        anchorX: animation.anchorX === undefined ? sheet.anchorX : positiveNumber(animation.anchorX, `${where}.anchorX`),
        anchorY: animation.anchorY === undefined ? sheet.anchorY : positiveNumber(animation.anchorY, `${where}.anchorY`),
    };
}

function cells(raw: unknown[], where: string, sheet: SpriteSheetInfo): number[] {
    const cellCount = sheet.columns * sheet.rows;
    return raw.map((frame, index) => {
        const cell = nonNegativeInteger(frame, `${where}[${index}]`);
        if (cell >= cellCount) {
            throw contractError(`${where}[${index}] (${cell}) 가 시트 칸 수(${cellCount})를 넘는다`);
        }
        return cell;
    });
}

// 지금 그릴 칸 번호를 고른다. seconds는 자세가 시작된 뒤 지난 시간, distance는 그동안 걸어서 이동한 거리, size는 몸 가로폭이다.
// intro가 있으면 한 번 재생한 뒤 frames를 반복한다.
// outroSeconds는 마무리 동작이 시작된 뒤 지난 시간이다(마무리 중이 아니면 null). outro가 있으면 한 번 재생하고 마지막 칸에 머문다.
export function frameAt(animation: Pick<SpriteAnimation, "frames" | "fps" | "stepRatio"> & { intro?: number[]; outro?: number[] }, seconds: number, distance: number, size: number, outroSeconds: number | null = null): number {
    const outro = animation.outro ?? [];
    if (outroSeconds !== null && outro.length > 0 && animation.fps !== undefined) {
        const step = Math.max(0, Math.floor(outroSeconds * animation.fps));
        return outro[Math.min(step, outro.length - 1)];
    }
    const intro = animation.intro ?? [];
    const count = animation.frames.length;
    let step = 0;
    if (animation.stepRatio !== undefined && size > 0) {
        step = Math.floor(distance / (animation.stepRatio * size));
    } else if (animation.fps !== undefined) {
        step = Math.floor(seconds * animation.fps);
    }
    step = Math.max(0, step);
    if (step < intro.length) {
        return intro[step];
    }
    return animation.frames[(step - intro.length) % count];
}

// 칸 번호의 시트 안 좌상단 좌표(px)를 구한다.
export function cellOrigin(cell: number, sheet: SpriteSheetInfo): { sx: number; sy: number } {
    return {
        sx: (cell % sheet.columns) * sheet.cellWidth,
        sy: Math.floor(cell / sheet.columns) * sheet.cellHeight,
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

function oneOf<T extends string>(value: unknown, choices: T[], where: string): T {
    if (typeof value !== "string" || !(choices as string[]).includes(value)) {
        throw contractError(`${where} 는 ${choices.map((choice) => `"${choice}"`).join(", ")} 중 하나여야 한다`);
    }
    return value as T;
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
