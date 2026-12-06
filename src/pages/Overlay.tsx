import { useEffect, useRef } from "react";
import { Channel, invoke } from "@tauri-apps/api/core";

import { drawLayer, fitCanvas, isBobbing } from "../lib/overlay/fallbackRenderer";
import { MotionTracker } from "../lib/overlay/motion";
import { NameTags } from "../lib/overlay/nameTags";
import { SpeechBubbles } from "../lib/overlay/speechBubbles";
import { PET_SPECIES } from "../lib/overlay/spriteManifest";
import { loadSpriteStage, type SpriteStage } from "../lib/overlay/spriteStage";
import type { OverlaySnapshot, SurfaceView } from "../types/overlay";

// 한 프레임에 진행할 수 있는 최대 시간(초). 오래 멈췄다가 돌아와도 애니메이션이 건너뛰지 않게 한다.
const MAX_FRAME_SECONDS = 0.1;
const MS_PER_SECOND = 1000;
// 펫을 잡고 있는 동안 오버레이에 붙이는 클래스. 커서를 grabbing 모양으로 바꾼다.
const GRABBING_CLASS = "is-grabbing";

// 펫을 오른쪽 클릭하면 웹뷰 기본 메뉴 대신 이름 짓기·돌려보내기 메뉴를 띄운다.
// 오버레이는 커서가 펫 위에 있을 때만 입력을 받는다. 어느 펫인지는 Rust가 커서 위치로 찾는다.
function openPetMenu(event: React.MouseEvent) {
    event.preventDefault();
    invoke("open_pet_menu").catch((error) => {
        console.error(`펫 메뉴를 띄우지 못했다: ${String(error)}`);
    });
}

// 모니터 하나를 덮는 투명 오버레이.
// Rust 스냅샷을 받아 보간하고, 스프라이트 캔버스에 펫을, 2D 캔버스에 발판(디버그)과 대체 그래픽, 이름표, 말풍선을 그린다.
function Overlay() {
    const stageRef = useRef<HTMLDivElement>(null);
    const spriteCanvasRef = useRef<HTMLCanvasElement>(null);
    const layerCanvasRef = useRef<HTMLCanvasElement>(null);

    useEffect(() => {
        const stageElement = stageRef.current;
        const spriteCanvas = spriteCanvasRef.current;
        const layerCanvas = layerCanvasRef.current;
        const layer = layerCanvas?.getContext("2d");
        if (!stageElement || !spriteCanvas || !layerCanvas || !layer) {
            return;
        }

        const tracker = new MotionTracker();
        const nameTags = new NameTags();
        const speechBubbles = new SpeechBubbles();
        let surfaces: SurfaceView[] = [];
        let stage: SpriteStage | null = null;
        let disposed = false;
        let frameId = 0;
        let lastFrameTime: number | null = null;
        // 마지막으로 캔버스 해상도를 맞춘 화면 배율.
        let fittedRatio = 0;

        const fit = (ratio: number) => {
            fitCanvas(spriteCanvas, ratio);
            fitCanvas(layerCanvas, ratio);
            fittedRatio = ratio;
        };

        const drawFrame = (time: number) => {
            frameId = 0;
            const elapsed = lastFrameTime === null ? 0 : Math.min(MAX_FRAME_SECONDS, (time - lastFrameTime) / MS_PER_SECOND);
            lastFrameTime = time;

            const frames = tracker.sample(time);
            const ratio = window.devicePixelRatio;
            // 모니터 구성이 바뀌어 창이 배율이 다른 화면으로 옮겨지면, 창 크기는 그대로인 채 배율만 바뀔 수 있다. 이때는 resize가 오지 않는다.
            if (ratio !== fittedRatio) {
                fit(ratio);
            }
            const sprites = stage;
            sprites?.draw(frames, ratio, elapsed);
            // 그림을 불러오지 못한 종은 대체 그래픽으로 그린다.
            const fallbackFrames = sprites ? frames.filter((frame) => !sprites.covers(frame.view.species)) : frames;
            drawLayer(layer, surfaces, fallbackFrames, ratio, time);
            // 말하는 펫은 머리 위에 말풍선이 뜨므로 이름표를 그리지 않는다.
            const namesActive = nameTags.draw(layer, frames.filter((frame) => !frame.view.speech), ratio, time);
            const speechActive = speechBubbles.draw(layer, frames, ratio);

            // 스프라이트 펫은 가만히 있어도 숨쉬기 같은 동작이 있어 계속 그린다. 대체 그래픽은 움직일 때만 그린다.
            const spritesActive = sprites?.hasActors() ?? false;
            const fallbackActive = fallbackFrames.length > 0 && (!tracker.isSettled(time) || fallbackFrames.some((frame) => isBobbing(frame.view.pose)));
            const keepDrawing = spritesActive || fallbackActive || namesActive || speechActive;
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
            frameId = requestAnimationFrame(drawFrame);
        };

        const resize = () => {
            fit(window.devicePixelRatio);
            scheduleFrame();
        };

        const channel = new Channel<OverlaySnapshot>();
        channel.onmessage = (snapshot) => {
            tracker.update(snapshot.pets, performance.now());
            surfaces = snapshot.surfaces;
            stageElement.classList.toggle(GRABBING_CLASS, snapshot.pets.some((pet) => pet.pose === "held"));
            scheduleFrame();
        };

        resize();
        window.addEventListener("resize", resize);
        invoke("subscribe_snapshot", { onSnapshot: channel }).catch((error) => {
            console.error(`스냅샷 구독에 실패했다: ${String(error)}`);
        });

        loadSpriteStage(spriteCanvas)
            .then((loaded) => {
                if (disposed) {
                    loaded?.dispose();
                    return;
                }
                if (!loaded) {
                    console.info("스프라이트 에셋이 없어 대체 그래픽을 사용한다.");
                    return;
                }
                console.info(`스프라이트 에셋으로 그린다: ${PET_SPECIES.filter((species) => loaded.covers(species)).join(", ")}`);
                stage = loaded;
                scheduleFrame();
            })
            .catch((error) => {
                console.warn(`스프라이트 에셋을 불러오지 못해 대체 그래픽을 사용한다: ${String(error)}`);
            });

        return () => {
            disposed = true;
            cancelAnimationFrame(frameId);
            window.removeEventListener("resize", resize);
            channel.onmessage = () => {};
            stage?.dispose();
            stage = null;
        };
    }, []);

    return (
        <div ref={stageRef} className="overlay-stage" onContextMenu={openPetMenu}>
            <canvas ref={spriteCanvasRef} className="overlay-canvas" />
            <canvas ref={layerCanvasRef} className="overlay-canvas" />
        </div>
    );
}

export default Overlay;
