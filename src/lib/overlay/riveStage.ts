import RiveRuntime from "@rive-app/webgl2-advanced";
import type {
    Artboard,
    File as RiveFile,
    RiveCanvas,
    StateMachineInstance,
    ViewModelInstance,
    ViewModelInstanceBoolean,
    ViewModelInstanceColor,
    ViewModelInstanceEnum,
    ViewModelInstanceTrigger,
    WrappedRenderer,
} from "@rive-app/webgl2-advanced";
import riveWasmUrl from "@rive-app/webgl2-advanced/rive.wasm?url";

import { rgbParts } from "./color";
import { footBox, scaleAboutX } from "./layout";
import type { RabbitFrame } from "./motion";
import { ARTBOARD_NAME, hasRiveSignature, PROP_BABY, PROP_FUR_COLOR, PROP_LAND, PROP_PATTERN, PROP_POSE, RIVE_ASSET_URL, STATE_MACHINE_NAME } from "./riveContract";
import type { ActorStage } from "./stage";
import type { RabbitView } from "../../types/overlay";

const OPAQUE_ALPHA = 255;

// 토끼 에셋을 불러와 Rive 무대를 만든다. 에셋이 없으면 null을 돌려주고, 계약을 어기면 예외를 던진다.
export async function loadRiveStage(canvas: HTMLCanvasElement): Promise<RiveStage | null> {
    const response = await fetch(RIVE_ASSET_URL);
    if (!response.ok) {
        return null;
    }
    const bytes = new Uint8Array(await response.arrayBuffer());
    if (!hasRiveSignature(bytes)) {
        return null;
    }

    // wasm은 번들에 포함된 파일을 사용한다. 런타임이 요청하는 파일 이름과 관계없이 같은 파일을 넘긴다.
    const rive = await RiveRuntime({ locateFile: () => riveWasmUrl });
    const file = await rive.load(bytes);
    const missing = describeMissingParts(file);
    if (missing) {
        file.unref();
        throw new Error(missing);
    }
    return new RiveStage(rive, file, rive.makeRenderer(canvas));
}

function describeMissingParts(file: RiveFile): string | null {
    const probe = file.artboardByName(ARTBOARD_NAME);
    if (!probe) {
        return `artboard "${ARTBOARD_NAME}" 가 없다`;
    }
    const machine = probe.stateMachineByName(STATE_MACHINE_NAME);
    probe.delete();
    return machine ? null : `state machine "${STATE_MACHINE_NAME}" 가 없다`;
}

// 하나의 캔버스에 여러 토끼 artboard 인스턴스를 그린다.
export class RiveStage implements ActorStage {
    private readonly actors = new Map<number, RabbitActor>();

    constructor(private readonly rive: RiveCanvas, private readonly file: RiveFile, private readonly renderer: WrappedRenderer) {}

    // Rive 런타임의 requestAnimationFrame을 사용해야 그리기 명령이 매 프레임 끝에 반영된다.
    requestFrame(callback: (time: number) => void): number {
        return this.rive.requestAnimationFrame(callback);
    }

    cancelFrame(id: number): void {
        this.rive.cancelAnimationFrame(id);
    }

    hasActors(): boolean {
        return this.actors.size > 0;
    }

    draw(frames: RabbitFrame[], ratio: number, elapsedSeconds: number): void {
        this.sync(frames);
        this.renderer.beginFrame(true);
        for (const frame of frames) {
            const actor = this.actors.get(frame.view.id);
            if (actor) {
                actor.advance(elapsedSeconds);
                actor.draw(this.rive, this.renderer, frame, ratio);
            }
        }
    }

    dispose(): void {
        for (const actor of this.actors.values()) {
            actor.dispose(this.renderer);
        }
        this.actors.clear();
        this.renderer.delete();
        this.file.unref();
        this.rive.cleanup();
    }

    // 이 모니터에 보이는 토끼마다 artboard 인스턴스를 하나씩 유지한다.
    private sync(frames: RabbitFrame[]): void {
        const visible = new Set<number>();
        for (const frame of frames) {
            visible.add(frame.view.id);
            let actor = this.actors.get(frame.view.id);
            if (!actor) {
                actor = new RabbitActor(this.rive, this.file);
                this.actors.set(frame.view.id, actor);
            }
            actor.apply(frame.view);
        }
        for (const [id, actor] of this.actors) {
            if (!visible.has(id)) {
                actor.dispose(this.renderer);
                this.actors.delete(id);
            }
        }
    }
}

// 토끼 한 마리의 artboard, state machine, view model 묶음.
class RabbitActor {
    private readonly artboard: Artboard;
    private readonly machine: StateMachineInstance;
    private readonly model: ViewModelInstance | null;
    private readonly pose: ViewModelInstanceEnum | null;
    private readonly baby: ViewModelInstanceBoolean | null;
    private readonly furColor: ViewModelInstanceColor | null;
    private readonly pattern: ViewModelInstanceEnum | null;
    private readonly land: ViewModelInstanceTrigger | null;
    private lastView: RabbitView | null = null;

    constructor(rive: RiveCanvas, file: RiveFile) {
        this.artboard = file.artboardByName(ARTBOARD_NAME);
        this.machine = new rive.StateMachineInstance(this.artboard.stateMachineByName(STATE_MACHINE_NAME), this.artboard);
        const viewModel = file.defaultArtboardViewModel(this.artboard);
        this.model = viewModel ? viewModel.instance() : null;
        if (this.model) {
            this.machine.bindViewModelInstance(this.model);
        }
        // 에셋에 없는 속성은 null이 되며, 그 경우 해당 표현만 생략된다.
        this.pose = this.model?.enum(PROP_POSE) ?? null;
        this.baby = this.model?.boolean(PROP_BABY) ?? null;
        this.furColor = this.model?.color(PROP_FUR_COLOR) ?? null;
        this.pattern = this.model?.enum(PROP_PATTERN) ?? null;
        this.land = this.model?.trigger(PROP_LAND) ?? null;
    }

    // 바뀐 값만 view model에 반영한다.
    apply(view: RabbitView): void {
        const last = this.lastView;
        if (!last || last.pose !== view.pose) {
            if (this.pose) {
                this.pose.value = view.pose;
            }
            // 떨어지다가 잡힌 경우(fall -> held)는 착지가 아니다.
            if (last?.pose === "fall" && (view.pose === "idle" || view.pose === "walk")) {
                this.land?.trigger();
            }
        }
        if ((!last || last.baby !== view.baby) && this.baby) {
            this.baby.value = view.baby;
        }
        if ((!last || last.furColor !== view.furColor) && this.furColor) {
            const { r, g, b } = rgbParts(view.furColor);
            this.furColor.argb(OPAQUE_ALPHA, r, g, b);
        }
        if ((!last || last.pattern !== view.pattern) && this.pattern) {
            this.pattern.value = view.pattern;
        }
        this.lastView = view;
    }

    advance(elapsedSeconds: number): void {
        this.machine.advanceAndApply(elapsedSeconds);
    }

    // artboard 아랫변 중앙을 발 위치에 맞추고, 방향 전환 정도(scaleX)만큼 좌우를 뒤집어 그린다.
    draw(rive: RiveCanvas, renderer: WrappedRenderer, frame: RabbitFrame, ratio: number): void {
        const bounds = this.artboard.bounds;
        const contentWidth = bounds.maxX - bounds.minX;
        if (contentWidth <= 0) {
            return;
        }
        const aspect = (bounds.maxY - bounds.minY) / contentWidth;
        const centerX = frame.x * ratio;
        const box = footBox(centerX, frame.y * ratio, frame.view.size * ratio, aspect);
        const matrix = rive.computeAlignment(rive.Fit.contain, rive.Alignment.bottomCenter, box, bounds);
        scaleAboutX(matrix, centerX, frame.scaleX);

        renderer.save();
        renderer.transform(matrix);
        this.artboard.draw(renderer);
        renderer.restore();
        matrix.delete();
    }

    dispose(renderer: WrappedRenderer): void {
        this.machine.delete();
        this.model?.unref();
        // WebGL 자원은 해당 컨텍스트가 활성화된 상태에서 해제해야 한다.
        renderer.bindContext?.();
        this.artboard.delete();
    }
}
