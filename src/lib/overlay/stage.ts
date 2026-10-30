import type { RabbitFrame } from "./motion";

// 토끼를 그리는 무대. Rive(WebGL2)나 스프라이트(2D)가 구현한다.
// 무대가 없으면 Overlay가 2D 보조 레이어에 대체 그래픽을 그린다.
export interface ActorStage {
    requestFrame(callback: (time: number) => void): number;
    cancelFrame(id: number): void;
    // 그리고 있는 개체가 있는지. 있으면 가만히 있어도 미세 동작이 있어 계속 그린다.
    hasActors(): boolean;
    draw(frames: RabbitFrame[], ratio: number, elapsedSeconds: number): void;
    dispose(): void;
}
