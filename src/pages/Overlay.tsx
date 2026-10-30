import { useEffect, useRef } from "react";
import { Channel, invoke } from "@tauri-apps/api/core";

import { drawLayer, fitCanvas } from "../lib/overlay/fallbackRenderer";
import { MotionTracker } from "../lib/overlay/motion";
import { loadRiveStage } from "../lib/overlay/riveStage";
import { loadSpriteStage } from "../lib/overlay/spriteStage";
import type { ActorStage } from "../lib/overlay/stage";
import type { OverlaySnapshot, SurfaceView } from "../types/overlay";

// 한 프레임에 진행할 수 있는 최대 시간(초). 오래 멈췄다가 돌아와도 애니메이션이 건너뛰지 않게 한다.
const MAX_FRAME_SECONDS = 0.1;
const MS_PER_SECOND = 1000;
// 토끼를 잡고 있는 동안 오버레이에 붙이는 클래스. 커서를 grabbing 모양으로 바꾼다.
const GRABBING_CLASS = "is-grabbing";

// 토끼 그림 에셋을 고른다. Rive 에셋이 있으면 Rive, 없으면 스프라이트를 쓰고, 둘 다 없으면 null이다.
async function loadActorStage(canvas: HTMLCanvasElement): Promise<ActorStage | null> {
    const rive = await loadRiveStage(canvas);
    if (rive) {
        console.info("Rive 에셋으로 토끼를 그린다.");
        return rive;
    }
    const sprite = await loadSpriteStage(canvas);
    if (sprite) {
        console.info("스프라이트 에셋으로 토끼를 그린다.");
    }
    return sprite;
}

// 모니터 하나를 덮는 투명 오버레이.
// Rust 스냅샷을 받아 보간하고, 개체 캔버스에 토끼(Rive 또는 스프라이트)를, 2D 캔버스에 발판(디버그)과 대체 그래픽을 그린다.
function Overlay() {
    const stageRef = useRef<HTMLDivElement>(null);
    const actorCanvasRef = useRef<HTMLCanvasElement>(null);
    const layerCanvasRef = useRef<HTMLCanvasElement>(null);

    useEffect(() => {
        const stageElement = stageRef.current;
        const actorCanvas = actorCanvasRef.current;
        const layerCanvas = layerCanvasRef.current;
        const layer = layerCanvas?.getContext("2d");
        if (!stageElement || !actorCanvas || !layerCanvas || !layer) {
            return;
        }

        const tracker = new MotionTracker();
        let surfaces: SurfaceView[] = [];
        let stage: ActorStage | null = null;
        let disposed = false;
        let frameId = 0;
        let frameOwner: ActorStage | null = null;
        let lastFrameTime: number | null = null;

        const cancelFrame = () => {
            if (frameId === 0) {
                return;
            }
            if (frameOwner) {
                frameOwner.cancelFrame(frameId);
            } else {
                cancelAnimationFrame(frameId);
            }
            frameId = 0;
        };

        const drawFrame = (time: number) => {
            frameId = 0;
            const elapsed = lastFrameTime === null ? 0 : Math.min(MAX_FRAME_SECONDS, (time - lastFrameTime) / MS_PER_SECOND);
            lastFrameTime = time;

            const frames = tracker.sample(time);
            const ratio = window.devicePixelRatio;
            stage?.draw(frames, ratio, elapsed);
            drawLayer(layer, surfaces, stage ? [] : frames, ratio, time);

            // Rive/스프라이트 토끼는 가만히 있어도 숨쉬기 같은 동작이 있어 계속 그린다. 대체 그래픽은 움직일 때만 그린다.
            const keepDrawing = stage
                ? stage.hasActors()
                : !tracker.isSettled(time) || frames.some((frame) => frame.view.pose === "walk");
            if (keepDrawing) {
                scheduleFrame();
            } else {
                lastFrameTime = null;
            }
        };

        const scheduleFrame = () => {
            if (disposed || frameId !== 0) {
                return;
            }
            frameOwner = stage;
            frameId = stage ? stage.requestFrame(drawFrame) : requestAnimationFrame(drawFrame);
        };

        const resize = () => {
            const ratio = window.devicePixelRatio;
            fitCanvas(actorCanvas, ratio);
            fitCanvas(layerCanvas, ratio);
            scheduleFrame();
        };

        const channel = new Channel<OverlaySnapshot>();
        channel.onmessage = (snapshot) => {
            tracker.update(snapshot.rabbits, performance.now());
            surfaces = snapshot.surfaces;
            stageElement.classList.toggle(GRABBING_CLASS, snapshot.rabbits.some((rabbit) => rabbit.pose === "held"));
            scheduleFrame();
        };

        resize();
        window.addEventListener("resize", resize);
        invoke("subscribe_snapshot", { onSnapshot: channel }).catch((error) => {
            console.error(`스냅샷 구독에 실패했다: ${String(error)}`);
        });

        loadActorStage(actorCanvas)
            .then((loaded) => {
                if (disposed) {
                    loaded?.dispose();
                    return;
                }
                if (!loaded) {
                    console.info("토끼 그림 에셋(Rive/스프라이트)이 없어 대체 그래픽을 사용한다.");
                    return;
                }
                cancelFrame();
                stage = loaded;
                scheduleFrame();
            })
            .catch((error) => {
                console.warn(`토끼 그림 에셋을 불러오지 못해 대체 그래픽을 사용한다: ${String(error)}`);
            });

        return () => {
            disposed = true;
            cancelFrame();
            window.removeEventListener("resize", resize);
            channel.onmessage = () => {};
            stage?.dispose();
            stage = null;
        };
    }, []);

    return (
        <div ref={stageRef} className="overlay-stage">
            <canvas ref={actorCanvasRef} className="overlay-canvas" />
            <canvas ref={layerCanvasRef} className="overlay-canvas" />
        </div>
    );
}

export default Overlay;
