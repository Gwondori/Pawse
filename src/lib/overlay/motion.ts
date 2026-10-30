import type { RabbitView } from "../../types/overlay";

// 스냅샷 사이를 보간하는 시간 범위(ms). 실제 수신 간격을 이 범위로 제한해 사용한다.
const MOTION_MIN_MS = 8;
const MOTION_MAX_MS = 50;
// 이보다 멀리 이동하면(구조, 다른 모니터에서 넘어옴 등) 보간하지 않고 바로 옮긴다.
const SNAP_DISTANCE = 120;
// 방향 전환에 걸리는 시간(ms).
export const TURN_MS = 160;

// 화면에 그릴 한 토끼의 상태.
export interface RabbitFrame {
    view: RabbitView;
    x: number;
    y: number;
    // 1은 오른쪽, -1은 왼쪽. 방향 전환 중에는 그 사이 값이다.
    scaleX: number;
}

interface Track {
    view: RabbitView;
    fromX: number;
    fromY: number;
    startedAt: number;
    duration: number;
    turnFrom: number;
    turnStartedAt: number;
}

// Rust 스냅샷(약 60Hz)을 화면 주사율(120Hz 등)에 맞게 이어 붙인다.
// 위치는 직전 표시 위치에서 새 목표까지 한 수신 간격 동안 선형 보간하고, 방향은 부드럽게 뒤집는다.
export class MotionTracker {
    private tracks = new Map<number, Track>();
    private lastUpdateAt: number | null = null;

    update(views: RabbitView[], now: number): void {
        const interval = clamp(this.lastUpdateAt === null ? MOTION_MAX_MS : now - this.lastUpdateAt, MOTION_MIN_MS, MOTION_MAX_MS);
        this.lastUpdateAt = now;

        const next = new Map<number, Track>();
        for (const view of views) {
            const previous = this.tracks.get(view.id);
            next.set(view.id, previous ? retarget(previous, view, now, interval) : appear(view, now));
        }
        this.tracks = next;
    }

    sample(now: number): RabbitFrame[] {
        return Array.from(this.tracks.values(), (track) => sampleTrack(track, now));
    }

    // 모든 이동과 방향 전환이 끝났는지 확인한다.
    isSettled(now: number): boolean {
        for (const track of this.tracks.values()) {
            if (now < track.startedAt + track.duration || now < track.turnStartedAt + TURN_MS) {
                return false;
            }
        }
        return true;
    }
}

function appear(view: RabbitView, now: number): Track {
    return {
        view,
        fromX: view.x,
        fromY: view.y,
        startedAt: now,
        duration: 0,
        turnFrom: view.facing,
        turnStartedAt: now - TURN_MS,
    };
}

function retarget(previous: Track, view: RabbitView, now: number, interval: number): Track {
    const current = sampleTrack(previous, now);
    const jumped = Math.hypot(view.x - current.x, view.y - current.y) > SNAP_DISTANCE;
    const turned = view.facing !== previous.view.facing;
    return {
        view,
        fromX: jumped ? view.x : current.x,
        fromY: jumped ? view.y : current.y,
        startedAt: now,
        duration: jumped ? 0 : interval,
        turnFrom: turned ? current.scaleX : previous.turnFrom,
        turnStartedAt: turned ? now : previous.turnStartedAt,
    };
}

function sampleTrack(track: Track, now: number): RabbitFrame {
    const progress = track.duration > 0 ? clamp((now - track.startedAt) / track.duration, 0, 1) : 1;
    const turn = easeInOut(clamp((now - track.turnStartedAt) / TURN_MS, 0, 1));
    return {
        view: track.view,
        x: lerp(track.fromX, track.view.x, progress),
        y: lerp(track.fromY, track.view.y, progress),
        scaleX: lerp(track.turnFrom, track.view.facing, turn),
    };
}

function lerp(from: number, to: number, t: number): number {
    return from + (to - from) * t;
}

function clamp(value: number, min: number, max: number): number {
    return Math.min(max, Math.max(min, value));
}

function easeInOut(t: number): number {
    return 0.5 - 0.5 * Math.cos(Math.PI * t);
}
