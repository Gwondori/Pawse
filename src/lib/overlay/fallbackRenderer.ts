import { cssColor } from "./color";
import type { RabbitFrame } from "./motion";
import type { RabbitPose, SurfaceKind, SurfaceView } from "../../types/overlay";

// 2D 보조 레이어. 발판 디버그 선과, Rive 에셋이 없을 때 쓰는 임시 네모 토끼를 그린다.

const OUTLINE_FACTOR = 0.45;
const OUTLINE_WIDTH = 1.5;
const PATCH_COLOR = "rgb(246, 244, 240)";
const CORNER_RATIO = 0.28;
const EAR_WIDTH_RATIO = 0.2;
const EAR_HEIGHT_RATIO = 0.5;
const EAR_GAP_RATIO = 0.12;
const EYE_RADIUS_RATIO = 0.07;
const EYE_OFFSET_X_RATIO = 0.22;
const EYE_OFFSET_Y_RATIO = 0.38;
const DUTCH_BAND_RATIO = 0.45;
const SPOT_RADIUS_RATIO = 0.16;
const WALK_BOB_RATIO = 0.06;
const WALK_BOB_PERIOD_MS = 250;

// 자세별 세로 늘림 비율. 떨어질 때와 잡혀 매달릴 때 몸이 길어진다.
const POSE_STRETCH: Record<RabbitPose, number> = {
    idle: 1,
    walk: 1,
    fall: 1.15,
    held: 1.3,
};

const SURFACE_STROKE: Record<SurfaceKind, string> = {
    window: "rgba(255, 72, 72, 0.9)",
    ground: "rgba(64, 156, 255, 0.9)",
    dock: "rgba(72, 200, 120, 0.9)",
};
const SURFACE_LINE_WIDTH = 2;

export interface BodyRect {
    left: number;
    top: number;
    width: number;
    height: number;
}

// 자세에 따른 몸 사각형을 계산한다. 발 위치(x, y)가 아랫변 중앙이다.
export function rabbitBody(frame: RabbitFrame, now: number): BodyRect {
    const { view } = frame;
    const stretch = POSE_STRETCH[view.pose];
    const height = view.size * stretch;
    const width = view.size / stretch;
    const bob = view.pose === "walk"
        ? Math.abs(Math.sin((now / WALK_BOB_PERIOD_MS) * Math.PI)) * view.size * WALK_BOB_RATIO
        : 0;
    return {
        left: frame.x - width / 2,
        top: frame.y - height - bob,
        width,
        height,
    };
}

// 캔버스 해상도를 화면 배율에 맞춘다.
export function fitCanvas(canvas: HTMLCanvasElement, ratio: number): void {
    canvas.width = Math.round(canvas.clientWidth * ratio);
    canvas.height = Math.round(canvas.clientHeight * ratio);
}

export function drawLayer(context: CanvasRenderingContext2D, surfaces: SurfaceView[], rabbits: RabbitFrame[], ratio: number, now: number): void {
    context.setTransform(1, 0, 0, 1, 0, 0);
    context.clearRect(0, 0, context.canvas.width, context.canvas.height);
    context.setTransform(ratio, 0, 0, ratio, 0, 0);

    for (const surface of surfaces) {
        drawSurface(context, surface);
    }
    for (const rabbit of rabbits) {
        drawRabbit(context, rabbit, now);
    }
}

function drawSurface(context: CanvasRenderingContext2D, surface: SurfaceView): void {
    context.strokeStyle = SURFACE_STROKE[surface.kind];
    context.lineWidth = SURFACE_LINE_WIDTH;
    context.beginPath();
    context.moveTo(surface.x1, surface.y);
    context.lineTo(surface.x2, surface.y);
    context.stroke();
}

function drawRabbit(context: CanvasRenderingContext2D, frame: RabbitFrame, now: number): void {
    const { view } = frame;
    const body = rabbitBody(frame, now);
    const outline = cssColor(view.furColor, OUTLINE_FACTOR);
    const centerX = body.left + body.width / 2;
    const earWidth = body.width * EAR_WIDTH_RATIO;
    const earHeight = body.height * EAR_HEIGHT_RATIO;
    const earGap = body.width * EAR_GAP_RATIO;

    context.save();
    // 진행 방향에 맞춰 몸 중심선 기준으로 좌우를 뒤집는다.
    context.translate(centerX, 0);
    context.scale(frame.scaleX, 1);
    context.translate(-centerX, 0);

    context.fillStyle = cssColor(view.furColor);
    context.strokeStyle = outline;
    context.lineWidth = OUTLINE_WIDTH;
    for (const earLeft of [centerX - earGap / 2 - earWidth, centerX + earGap / 2]) {
        context.beginPath();
        context.roundRect(earLeft, body.top - earHeight, earWidth, earHeight + body.height * CORNER_RATIO, earWidth / 2);
        context.fill();
        context.stroke();
    }

    context.beginPath();
    context.roundRect(body.left, body.top, body.width, body.height, body.width * CORNER_RATIO);
    context.fill();
    context.save();
    context.clip();
    drawPattern(context, frame, body);
    context.restore();
    context.stroke();

    context.fillStyle = outline;
    context.beginPath();
    context.arc(centerX + body.width * EYE_OFFSET_X_RATIO, body.top + body.height * EYE_OFFSET_Y_RATIO, Math.max(1, body.width * EYE_RADIUS_RATIO), 0, Math.PI * 2);
    context.fill();
    context.restore();
}

// 무늬를 대략적으로 표시한다. 실제 무늬는 Rive 에셋이 그린다.
function drawPattern(context: CanvasRenderingContext2D, frame: RabbitFrame, body: BodyRect): void {
    context.fillStyle = PATCH_COLOR;
    if (frame.view.pattern === "dutch") {
        context.fillRect(body.left, body.top + body.height * (1 - DUTCH_BAND_RATIO), body.width, body.height * DUTCH_BAND_RATIO);
    } else if (frame.view.pattern === "broken") {
        const radius = body.width * SPOT_RADIUS_RATIO;
        context.beginPath();
        context.arc(body.left + body.width * 0.3, body.top + body.height * 0.7, radius, 0, Math.PI * 2);
        context.arc(body.left + body.width * 0.72, body.top + body.height * 0.3, radius * 0.8, 0, Math.PI * 2);
        context.fill();
    }
}
