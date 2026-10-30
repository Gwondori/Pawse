// src-tauri/src/habitat/model/dto.rs 의 스냅샷 구조와 일치해야 한다.

// 자세. 스프라이트 설정(public/sprites/sprite.json)의 poses 키와 이름이 같다.
export type RabbitPose = "idle" | "walk" | "fall" | "held";

// 무늬. 대체 그래픽이 흰 부분을 그릴 때 쓴다.
export type CoatPattern = "solid" | "dutch" | "broken";

export type SurfaceKind = "window" | "ground" | "dock";

export interface RabbitView {
    id: number;
    // 발 중앙 x (오버레이 기준 CSS px)
    x: number;
    // 발 위치 y (그림의 아랫변)
    y: number;
    // 그림 가로폭 (CSS px)
    size: number;
    // 털색 0xRRGGBB
    furColor: number;
    pattern: CoatPattern;
    // 진행 방향: -1 왼쪽, 1 오른쪽
    facing: number;
    pose: RabbitPose;
    baby: boolean;
}

export interface SurfaceView {
    kind: SurfaceKind;
    x1: number;
    x2: number;
    y: number;
}

export interface OverlaySnapshot {
    rabbits: RabbitView[];
    surfaces: SurfaceView[];
}
