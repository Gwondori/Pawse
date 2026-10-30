import type { RabbitFrame } from "./motion";
import { cellOrigin, frameAt, parseManifest, SPRITE_BASE_URL, SPRITE_MANIFEST_URL, type SpriteManifest } from "./spriteManifest";
import type { ActorStage } from "./stage";

const JSON_CONTENT_TYPE = "application/json";
// 여러 마리가 같은 박자로 움직이지 않도록 개체 ID마다 애니메이션 시작 시점을 이만큼씩 어긋나게 한다(초).
const PHASE_STEP_SECONDS = 0.37;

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

async function loadSheets(manifest: SpriteManifest): Promise<Map<string, HTMLImageElement>> {
    const entries = await Promise.all(
        Object.entries(manifest.sheets).map(async ([name, sheet]) => {
            const image = new Image();
            image.src = `${SPRITE_BASE_URL}${sheet.url}`;
            await image.decode();
            const width = sheet.columns * manifest.cellWidth;
            const height = sheet.rows * manifest.cellHeight;
            if (image.naturalWidth !== width || image.naturalHeight !== height) {
                throw new Error(`스프라이트 계약 위반: 시트 "${name}" 크기(${image.naturalWidth}x${image.naturalHeight})가 칸 수와 칸 크기로 계산한 ${width}x${height} 와 다르다`);
            }
            return [name, image] as const;
        }),
    );
    return new Map(entries);
}

// 개체별 애니메이션 상태. 걷기 프레임은 실제 이동 거리로 고른다.
interface ActorState {
    lastX: number;
    walked: number;
}

// 하나의 2D 캔버스에 여러 개체를 스프라이트로 그린다.
export class SpriteStage implements ActorStage {
    private readonly actors = new Map<number, ActorState>();
    private clock = 0;

    constructor(private readonly context: CanvasRenderingContext2D, private readonly manifest: SpriteManifest, private readonly images: Map<string, HTMLImageElement>) {}

    requestFrame(callback: (time: number) => void): number {
        return requestAnimationFrame(callback);
    }

    cancelFrame(id: number): void {
        cancelAnimationFrame(id);
    }

    hasActors(): boolean {
        return this.actors.size > 0;
    }

    draw(frames: RabbitFrame[], ratio: number, elapsedSeconds: number): void {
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

    // 이 모니터에 보이는 개체의 상태만 유지하고, 걷는 동안 이동한 거리를 누적한다.
    private sync(frames: RabbitFrame[]): void {
        const visible = new Set<number>();
        for (const frame of frames) {
            visible.add(frame.view.id);
            const actor = this.actors.get(frame.view.id);
            if (!actor) {
                this.actors.set(frame.view.id, { lastX: frame.x, walked: 0 });
                continue;
            }
            if (frame.view.pose === "walk") {
                actor.walked += Math.abs(frame.x - actor.lastX);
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
    private drawActor(frame: RabbitFrame, ratio: number): void {
        const { manifest } = this;
        const animation = manifest.poses[frame.view.pose];
        const image = this.images.get(animation.sheet);
        const actor = this.actors.get(frame.view.id);
        if (!image || !actor) {
            return;
        }
        const cell = frameAt(animation, this.clock + frame.view.id * PHASE_STEP_SECONDS, actor.walked, frame.view.size);
        const { sx, sy } = cellOrigin(cell, manifest.sheets[animation.sheet], manifest);
        const scale = (frame.view.size / manifest.bodyWidth) * ratio;
        this.context.setTransform(scale * frame.scaleX, 0, 0, scale, frame.x * ratio, frame.y * ratio);
        this.context.drawImage(image, sx, sy, manifest.cellWidth, manifest.cellHeight, -manifest.anchorX, -manifest.anchorY, manifest.cellWidth, manifest.cellHeight);
    }
}
