// src-tauri/src/habitat/model/dto.rs 의 스냅샷 구조와 일치해야 한다.

// 종. 그림은 public/sprites/<종>/sprite.json에서 읽는다. src-tauri의 SpeciesView와 이름이 같다.
export type PetSpecies = "rabbit" | "maltese";

// 자세. 스프라이트 설정(public/sprites/<종>/sprite.json)의 poses 키와 이름이 같다.
// run은 깡충깡충 빠르게 달리는 자세이다.
// petted는 커서가 몸 위에 머물러 쓰다듬어지고 있는 자세이다.
// look, sniff, groom은 쉬는 동안 하는 잔동작(둘러보기, 킁킁거리기, 귀 닦기)이다.
// doze, sleep, roll은 앉거나 누워 오래 쉬는 자세(졸기, 엎드려 자기, 뒹굴기)이다.
// poked는 클릭에 놀라 제자리에서 뛰어오르는 자세이다.
// crouch는 더 높은 발판으로 뛰기 전에 웅크리기, jump는 공중에서 솟아오르는 중(내려오는 중은 fall), land는 착지하며 움츠렸다 일어서기이다.
export type PetPose = "idle" | "walk" | "run" | "fall" | "held" | "petted" | "look" | "sniff" | "groom" | "doze" | "sleep" | "roll" | "poked" | "crouch" | "jump" | "land";

// 무늬. 대체 그래픽이 흰 부분을 그릴 때 쓴다.
export type CoatPattern = "solid" | "dutch" | "broken";

export type SurfaceKind = "window" | "ground" | "dock";

export interface PetView {
    id: number;
    name: string | null;
    nameVisible: boolean;
    topHeight: number;
    species: PetSpecies;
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
    pose: PetPose;
    // 자세를 끝내는 마무리 동작(눈 뜨기, 일어나기) 중이다. 애니메이션의 outro 칸을 한 번 재생한다.
    outro: boolean;
    // 지금 하는 말. 머리 위 말풍선으로 그린다. 말이 없으면 null이다.
    speech: string | null;
}

export interface SurfaceView {
    kind: SurfaceKind;
    x1: number;
    x2: number;
    y: number;
}

export interface OverlaySnapshot {
    pets: PetView[];
    surfaces: SurfaceView[];
}
