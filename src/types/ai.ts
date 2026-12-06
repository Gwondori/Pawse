// src-tauri ai::model::dto 와 같은 모양이다.

import type { PetSpecies } from "./overlay";

export type AiProvider = "claude";

export interface ModelView {
    id: string;
    name: string;
}

export interface ProviderView {
    id: AiProvider;
    label: string;
    consoleUrl: string;
}

// 행동 지휘(AI가 펫들의 할 일을 짜 주는 것)와 먼저 말 걸기 설정. set_ai_direction에 이 모양 그대로 보낸다.
export interface Direction {
    enabled: boolean;
    // 계획을 새로 받는 간격(초).
    intervalSeconds: number;
    // 하루에 계획을 받는 횟수의 상한.
    dailyLimit: number;
    // 계획에 든 말을 펫이 먼저 건넨다.
    speakFirst: boolean;
    // 먼저 말을 건넨 뒤 다시 건네기까지의 최소 간격(분).
    speakGapMinutes: number;
}

export interface DirectionView extends Direction {
    // 고칠 수 있는 범위(최소, 최대).
    intervalRange: [number, number];
    dailyLimitRange: [number, number];
    speakGapRange: [number, number];
    // 고른 모델로는 행동 지휘를 쓸 수 없으면 그 이유.
    unavailable: string | null;
    // 업체가 요청을 받지 않아 계획 받기를 멈췄으면 그 이유. 설정을 바꾸면 다시 해 본다.
    halted: string | null;
    // 커서가 이만큼(초) 멈춰 있으면 자리에 없는 것으로 보고 계획을 받지 않는다.
    idleSeconds: number;
}

export interface Tokens {
    // 캐시를 거치지 않은 입력.
    input: number;
    output: number;
    cacheRead: number;
    cacheWrite: number;
}

// 요청 횟수와 토큰 수의 합계.
export interface Tally {
    chats: number;
    plans: number;
    tokens: Tokens;
}

export interface Usage {
    version: number;
    // today가 가리키는 날(2026-12-05 형식).
    day: string;
    today: Tally;
    // 처음 세기 시작한 날. 아직 보낸 요청이 없으면 빈 글이다.
    since: string;
    total: Tally;
}

// 설정 창의 AI 탭 전체 내용. 키 자체는 오지 않고 있는지만 온다.
export interface AiView {
    provider: AiProvider;
    providers: ProviderView[];
    hasKey: boolean;
    model: ModelView | null;
    // 이번 실행에서 업체에게 받은 모델 목록. 아직 받지 않았으면 비어 있다.
    models: ModelView[];
    modelsError: string | null;
    extraPrompt: string;
    maxPromptChars: number;
    // 키와 모델이 다 있어 대화할 수 있다.
    ready: boolean;
    turnCount: number;
    memoryError: string | null;
    filePath: string;
    memoryPath: string;
    saveError: string | null;
    direction: DirectionView;
    usage: Usage;
}

export type Speaker = "user" | "pet";

export interface TurnView {
    speaker: Speaker;
    // 사용자의 말이면 말을 건 펫, 펫의 말이면 말한 펫.
    pet: string;
    text: string;
}

export interface ChatView {
    pet: string;
    species: PetSpecies;
    ready: boolean;
    maxInputChars: number;
    turns: TurnView[];
}

export interface ChatReplyView {
    pet: string;
    text: string;
}
