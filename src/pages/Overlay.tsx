import { useEffect, useRef } from "react";
import { Channel, invoke } from "@tauri-apps/api/core";

import { drawLayer, fitCanvas } from "../lib/overlay/fallbackRenderer";
import { MotionTracker } from "../lib/overlay/motion";
import { loadRiveStage, type RiveStage } from "../lib/overlay/riveStage";
import type { OverlaySnapshot, SurfaceView } from "../types/overlay";

// 한 프레임에 진행할 수 있는 최대 시간(초). 오래 멈췄다가 돌아와도 애니메이션이 건너뛰지 않게 한다.
const MAX_FRAME_SECONDS = 0.1;
const MS_PER_SECOND = 1000;
// 토끼를 잡고 있는 동안 오버레이에 붙이는 클래스. 커서를 grabbing 모양으로 바꾼다.
const GRABBING_CLASS = "is-grabbing";

// 모니터 하나를 덮는 투명 오버레이.
// Rust 스냅샷을 받아 보간하고, Rive 캔버스에 토끼를, 2D 캔버스에 발판(디버그)과 대체 그래픽을 그린다.
function Overlay() {
    const stageRef = useRef<HTMLDivElement>(null);
    const riveCanvasRef = useRef<HTMLCanvasElement>(null);
    const layerCanvasRef = useRef<HTMLCanvasElement>(null);

    useEffect(() => {
        const stageElement = stageRef.current;
        const riveCanvas = riveCanvasRef.current;
        const layerCanvas = layerCanvasRef.current;
        const layer = layerCanvas?.getContext("2d");
        if (!stageElement || !riveCanvas || !layerCanvas || !layer) {
            return;
        }

        const tracker = new MotionTracker();
        let surfaces: SurfaceView[] = [];
        let stage: RiveStage | null = null;
        let disposed = false;
        let frameId = 0;
        let frameOwner: RiveStage | null = null;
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

            // Rive 토끼는 가만히 있어도 숨쉬기 같은 동작이 있어 계속 그린다. 대체 그래픽은 움직일 때만 그린다.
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
            fitCanvas(riveCanvas, ratio);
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

        loadRiveStage(riveCanvas)
            .then((loaded) => {
                if (disposed) {
                    loaded?.dispose();
                    return;
                }
                if (!loaded) {
                    console.info("Rive 토끼 에셋이 없어 대체 그래픽을 사용한다.");
                    return;
                }
                cancelFrame();
                stage = loaded;
                scheduleFrame();
            })
            .catch((error) => {
                console.warn(`Rive 에셋을 불러오지 못해 대체 그래픽을 사용한다: ${String(error)}`);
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
            <canvas ref={riveCanvasRef} className="overlay-canvas" />
            <canvas ref={layerCanvasRef} className="overlay-canvas" />
        </div>
    );
}

export default Overlay;
