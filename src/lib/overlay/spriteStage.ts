import type { PetFrame } from "./motion";
import { cellOrigin, frameAt, parseManifest, SPRITE_BASE_URL, SPRITE_MANIFEST_URL, type SpriteManifest } from "./spriteManifest";
import type { PetPose } from "../../types/overlay";

const JSON_CONTENT_TYPE = "application/json";

// 스프라이트 에셋을 불러와 무대를 만든다. 에셋이 없으면 null을 돌려주고, 계약을 어기면 예외를 던진다.
export async function loadSpriteStage(canvas: HTMLCanvasElement): Promise<SpriteStage | null> {
    const response = await fetch(SPRITE_MANIFEST_URL);
    // 개발 서버는 없는 파일 요청에 index.html을 돌려줄 수 있으므로 형식으로 확인한다.
    if (!response.ok || !response.headers.get("content-type")?.includes(JSON_CONTENT_TYPE)) {
        return null;
    }
    const manifest = parseManifest(await response.json());
    const images = await loadSheets(manifest);
    const context = canvas.getContext("2d");
    if (!context) {
        throw new Error("스프라이트 캔버스의 2D 컨텍스트를 만들지 못했다");
    }
    return new SpriteStage(context, manifest, images);
}

async function loadSheets(manifest: SpriteManifest): Promise<Map<string, CanvasImageSource>> {
    const entries = await Promise.all(
        Object.entries(manifest.sheets).map(async ([name, sheet]) => {
            const image = new Image();
            image.src = `${SPRITE_BASE_URL}${sheet.url}`;
            await image.decode();
            const width = sheet.columns * sheet.cellWidth;
            const height = sheet.rows * sheet.cellHeight;
            if (image.naturalWidth !== width || image.naturalHeight !== height) {
                throw new Error(`스프라이트 계약 위반: 시트 "${name}" 크기(${image.naturalWidth}x${image.naturalHeight})가 칸 수와 칸 크기로 계산한 ${width}x${height} 와 다르다`);
            }
            return [name, image as CanvasImageSource] as const;
        }),
    );
    return new Map(entries);
}

// 개체별 애니메이션 상태. 자세가 바뀌면 애니메이션을 처음 칸부터 다시 재생한다.
// 시트들이 모두 서 있는 자세로 시작하므로, 걷다 멈추거나 멈췄다 걸을 때 그림이 튀지 않는다.
interface ActorState {
    pose: PetPose;
    // 지금 자세가 시작된 무대 시각(초). 시간에 따라 넘기는 애니메이션의 기준이다.
    poseStartedAt: number;
    lastX: number;
    // 지금 자세에서 걷거나 달려서 이동한 거리. 이동 거리로 넘기는(stepRatio) 프레임을 고르는 데 쓴다.
    walked: number;
    // 마무리 동작(outro)이 시작된 무대 시각(초). 마무리 중이 아니면 null이다.
    outroStartedAt: number | null;
}

// 하나의 2D 캔버스에 여러 개체를 스프라이트로 그린다.
export class SpriteStage {
    private readonly actors = new Map<number, ActorState>();
    private clock = 0;

    constructor(private readonly context: CanvasRenderingContext2D, private readonly manifest: SpriteManifest, private readonly images: Map<string, CanvasImageSource>) {}

    // 그리고 있는 개체가 있는지. 있으면 가만히 있어도 idle 동작이 있어 계속 그린다.
    hasActors(): boolean {
        return this.actors.size > 0;
    }

    draw(frames: PetFrame[], ratio: number, elapsedSeconds: number): void {
        this.clock += elapsedSeconds;
        this.sync(frames);
        this.clear();
        // 캔버스 크기를 바꾸면 컨텍스트 설정이 초기화되므로 매번 지정한다.
        this.context.imageSmoothingQuality = "high";
        for (const frame of frames) {
            this.drawActor(frame, ratio);
        }
        this.context.setTransform(1, 0, 0, 1, 0, 0);
    }

    dispose(): void {
        this.actors.clear();
        this.clear();
    }

    private clear(): void {
        this.context.setTransform(1, 0, 0, 1, 0, 0);
        this.context.clearRect(0, 0, this.context.canvas.width, this.context.canvas.height);
    }

    // 이 모니터에 보이는 개체의 상태만 유지하고, 자세가 바뀐 시각, 걷는 동안 이동한 거리, 마무리 동작이 시작된 시각을 기록한다.
    private sync(frames: PetFrame[]): void {
        const visible = new Set<number>();
        for (const frame of frames) {
            const { id, pose, outro } = frame.view;
            visible.add(id);
            const actor = this.actors.get(id);
            if (!actor) {
                this.actors.set(id, { pose, poseStartedAt: this.clock, lastX: frame.x, walked: 0, outroStartedAt: outro ? this.clock : null });
                continue;
            }
            if (actor.pose !== pose) {
                actor.pose = pose;
                actor.poseStartedAt = this.clock;
                actor.walked = 0;
                actor.outroStartedAt = null;
            } else if (this.manifest.poses[pose].stepRatio !== undefined) {
                actor.walked += Math.abs(frame.x - actor.lastX);
            }
            if (!outro) {
                actor.outroStartedAt = null;
            } else if (actor.outroStartedAt === null) {
                actor.outroStartedAt = this.clock;
            }
            actor.lastX = frame.x;
        }
        for (const id of this.actors.keys()) {
            if (!visible.has(id)) {
                this.actors.delete(id);
            }
        }
    }

    // 칸 안의 발 위치(anchor)를 개체의 발 위치에 맞추고, 방향 전환 정도(scaleX)만큼 좌우를 뒤집어 그린다.
    // 그림이 왼쪽을 보고 있으면 한 번 더 뒤집어 개체가 바라보는 쪽과 맞춘다.
    private drawActor(frame: PetFrame, ratio: number): void {
        const { manifest } = this;
        const animation = manifest.poses[frame.view.pose];
        const sheet = manifest.sheets[animation.sheet];
        const image = this.images.get(animation.sheet);
        const actor = this.actors.get(frame.view.id);
        if (!image || !actor) {
            return;
        }
        const outroSeconds = actor.outroStartedAt === null ? null : this.clock - actor.outroStartedAt;
        const cell = frameAt(animation, this.clock - actor.poseStartedAt, actor.walked, frame.view.size, outroSeconds);
        const { sx, sy } = cellOrigin(cell, sheet);
        const scale = (frame.view.size / manifest.bodyWidth) * ratio;
        const mirror = manifest.facing === "left" ? -1 : 1;
        this.context.setTransform(scale * frame.scaleX * mirror, 0, 0, scale, frame.x * ratio, frame.y * ratio);
        this.context.drawImage(image, sx, sy, sheet.cellWidth, sheet.cellHeight, -animation.anchorX, -animation.anchorY, sheet.cellWidth, sheet.cellHeight);
    }
}
