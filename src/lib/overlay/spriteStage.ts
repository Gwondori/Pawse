import type { PetFrame } from "./motion";
import { cellOrigin, frameAt, parseManifest, PET_SPECIES, spriteFolderUrl, spriteManifestUrl, type SpriteAnimation, type SpriteManifest } from "./spriteManifest";
import type { PetPose, PetSpecies } from "../../types/overlay";

const JSON_CONTENT_TYPE = "application/json";

// 한 종의 그림. 설정과 시트 이름별 이미지이다.
export interface SpeciesSprites {
    manifest: SpriteManifest;
    images: Map<string, CanvasImageSource>;
}

// 종마다 스프라이트 에셋을 불러와 무대를 만든다.
// 에셋이 없거나 계약을 어긴 종은 빼고 이유를 로그에 남긴다. 그 종은 대체 그래픽으로 그린다(SpriteStage.covers).
// 불러온 종이 하나도 없으면 null을 돌려준다.
export async function loadSpriteStage(canvas: HTMLCanvasElement): Promise<SpriteStage | null> {
    const loaded = await Promise.all(
        PET_SPECIES.map(async (species) => {
            try {
                const sprites = await loadSpecies(species);
                if (!sprites) {
                    console.info(`스프라이트 에셋이 없는 종: ${species}`);
                }
                return [species, sprites] as const;
            } catch (error) {
                console.warn(`스프라이트 에셋을 불러오지 못한 종: ${species}: ${String(error)}`);
                return [species, null] as const;
            }
        }),
    );
    const art = new Map<PetSpecies, SpeciesSprites>();
    for (const [species, sprites] of loaded) {
        if (sprites) {
            art.set(species, sprites);
        }
    }
    if (art.size === 0) {
        return null;
    }
    const context = canvas.getContext("2d");
    if (!context) {
        throw new Error("스프라이트 캔버스의 2D 컨텍스트를 만들지 못했다");
    }
    return new SpriteStage(context, art);
}

// 한 종의 설정과 시트를 불러온다. 설정 파일이 없으면 null이고, 계약을 어기면 예외를 던진다.
async function loadSpecies(species: PetSpecies): Promise<SpeciesSprites | null> {
    const response = await fetch(spriteManifestUrl(species));
    // 개발 서버는 없는 파일 요청에 index.html을 돌려줄 수 있으므로 형식으로 확인한다.
    if (!response.ok || !response.headers.get("content-type")?.includes(JSON_CONTENT_TYPE)) {
        return null;
    }
    const manifest = parseManifest(await response.json());
    return { manifest, images: await loadSheets(species, manifest) };
}

async function loadSheets(species: PetSpecies, manifest: SpriteManifest): Promise<Map<string, CanvasImageSource>> {
    const entries = await Promise.all(
        Object.entries(manifest.sheets).map(async ([name, sheet]) => {
            const image = new Image();
            image.src = `${spriteFolderUrl(species)}${sheet.url}`;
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
    // 지금 자세에 쓰는 애니메이션의 번호(SpriteManifest.variants). 자세가 시작될 때 고르고 끝날 때까지 바꾸지 않는다.
    variant: number;
    // 지금 자세가 시작된 무대 시각(초). 시간에 따라 넘기는 애니메이션의 기준이다.
    poseStartedAt: number;
    lastX: number;
    // 지금 자세에서 걷거나 달려서 이동한 거리. 이동 거리로 넘기는(stepRatio) 프레임을 고르는 데 쓴다.
    walked: number;
    // 마무리 동작(outro)이 시작된 무대 시각(초). 마무리 중이 아니면 null이다.
    outroStartedAt: number | null;
}

// count개 가운데 하나의 번호를 고른다.
export type VariantPicker = (count: number) => number;

function pickAtRandom(count: number): number {
    return Math.floor(Math.random() * count);
}

// 하나의 2D 캔버스에 여러 개체를 스프라이트로 그린다. 개체마다 제 종의 그림을 쓴다.
export class SpriteStage {
    private readonly actors = new Map<number, ActorState>();
    private clock = 0;

    // pick은 그림이 여러 벌인 자세에서 어느 것을 그릴지 고른다. 기본은 무작위이다.
    constructor(private readonly context: CanvasRenderingContext2D, private readonly art: Map<PetSpecies, SpeciesSprites>, private readonly pick: VariantPicker = pickAtRandom) {}

    // 이 종의 그림이 있는지. 없는 종은 그리지 않으므로 호출한 쪽이 대체 그래픽으로 그린다.
    covers(species: PetSpecies): boolean {
        return this.art.has(species);
    }

    // 그리고 있는 개체가 있는지. 있으면 가만히 있어도 idle 동작이 있어 계속 그린다.
    hasActors(): boolean {
        return this.actors.size > 0;
    }

    // 그림이 있는 종의 개체만 그린다.
    draw(frames: PetFrame[], ratio: number, elapsedSeconds: number): void {
        const drawn = frames.filter((frame) => this.covers(frame.view.species));
        this.clock += elapsedSeconds;
        this.sync(drawn);
        this.clear();
        // 캔버스 크기를 바꾸면 컨텍스트 설정이 초기화되므로 매번 지정한다.
        this.context.imageSmoothingQuality = "high";
        for (const frame of drawn) {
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
                this.actors.set(id, { pose, variant: this.chooseVariant(frame), poseStartedAt: this.clock, lastX: frame.x, walked: 0, outroStartedAt: outro ? this.clock : null });
                continue;
            }
            if (actor.pose !== pose) {
                actor.pose = pose;
                actor.variant = this.chooseVariant(frame);
                actor.poseStartedAt = this.clock;
                actor.walked = 0;
                actor.outroStartedAt = null;
            } else if (this.animationOf(frame, actor).stepRatio !== undefined) {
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
        const { manifest, images } = this.spritesOf(frame);
        const actor = this.actors.get(frame.view.id);
        if (!actor) {
            return;
        }
        const animation = this.animationOf(frame, actor);
        const sheet = manifest.sheets[animation.sheet];
        const image = images.get(animation.sheet);
        if (!image) {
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

    // 이 개체가 새로 시작하는 자세에 쓸 애니메이션 번호. 그림이 한 벌뿐이면 고를 것이 없다.
    private chooseVariant(frame: PetFrame): number {
        const count = this.spritesOf(frame).manifest.variants[frame.view.pose].length;
        return count > 1 ? Math.min(Math.max(0, Math.floor(this.pick(count))), count - 1) : 0;
    }

    // 이 개체가 지금 자세에서 쓰는 애니메이션.
    private animationOf(frame: PetFrame, actor: ActorState): SpriteAnimation {
        const animations = this.spritesOf(frame).manifest.variants[actor.pose];
        return animations[actor.variant] ?? animations[0];
    }

    // draw가 그림이 있는 종의 개체만 넘기므로 항상 있다.
    private spritesOf(frame: PetFrame): SpeciesSprites {
        const sprites = this.art.get(frame.view.species);
        if (!sprites) {
            throw new Error(`그림이 없는 종의 개체를 그리려 했다: ${frame.view.species}`);
        }
        return sprites;
    }
}
