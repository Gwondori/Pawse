import type { PetFrame } from "./motion";

const FONT = '13px system-ui, -apple-system, "Segoe UI", "Apple SD Gothic Neo", "Malgun Gothic", sans-serif';
const LINE_HEIGHT = 18;
const PADDING_X = 12;
const PADDING_Y = 9;
// 글이 차지할 수 있는 가장 넓은 폭과 가장 많은 줄 수. 넘는 글은 마지막 줄 끝을 줄임표로 바꾼다.
const MAX_TEXT_WIDTH = 240;
const MAX_LINES = 8;
const MIN_WIDTH = 44;
const RADIUS = 12;
// 말풍선 아래의 꼬리. 머리 쪽을 가리킨다.
const TAIL_HEIGHT = 7;
const TAIL_HALF_WIDTH = 6;
const HEAD_GAP = 3;
const SCREEN_MARGIN = 6;
const ELLIPSIS = "…";
const FILL = "rgba(255, 255, 255, 0.97)";
const STROKE = "rgba(35, 38, 43, 0.35)";
const TEXT = "#23262b";

// 글의 가로폭(px)을 재는 함수. 캔버스의 measureText를 쓰고, 테스트에서는 글자 수로 대신한다.
export type Measure = (text: string) => number;

// 글을 폭에 맞춰 줄로 나눈다. 낱말 사이에서 나누고, 한 낱말이 폭보다 길면 글자에서 나눈다.
// 줄이 maxLines를 넘으면 그 뒤는 버리고 마지막 줄 끝에 줄임표를 붙인다.
export function wrapLines(text: string, maxWidth: number, maxLines: number, measure: Measure): string[] {
    const lines: string[] = [];
    for (const paragraph of text.split("\n")) {
        let line = "";
        for (const word of paragraph.split(/\s+/).filter((part) => part.length > 0)) {
            const joined = line === "" ? word : `${line} ${word}`;
            if (measure(joined) <= maxWidth) {
                line = joined;
                continue;
            }
            if (line !== "") {
                lines.push(line);
            }
            line = "";
            // 한 줄에 들어가지 않는 낱말은 글자 단위로 나눈다(이모지 같은 한 글자가 쪼개지지 않게 코드 포인트로 센다).
            for (const letter of Array.from(word)) {
                if (line !== "" && measure(line + letter) > maxWidth) {
                    lines.push(line);
                    line = "";
                }
                line += letter;
            }
        }
        if (line !== "") {
            lines.push(line);
        }
    }
    if (lines.length <= maxLines) {
        return lines;
    }
    const kept = lines.slice(0, maxLines);
    const letters = Array.from(kept[maxLines - 1]);
    while (letters.length > 0 && measure(letters.join("") + ELLIPSIS) > maxWidth) {
        letters.pop();
    }
    kept[maxLines - 1] = letters.join("") + ELLIPSIS;
    return kept;
}

export interface BubbleBox {
    x: number;
    y: number;
    width: number;
    height: number;
    // 꼬리 끝의 x. 말풍선이 화면 끝에 밀려도 머리 쪽을 가리킨다.
    tailX: number;
}

// 머리 위에 놓을 말풍선의 자리. 화면 밖으로 나가지 않게 한다.
// headX, headTop은 머리 꼭대기의 가운데 위치(오버레이 기준 px)이다.
export function placeBubble(headX: number, headTop: number, textWidth: number, lineCount: number, screenWidth: number, screenHeight: number): BubbleBox {
    const width = Math.min(Math.max(MIN_WIDTH, textWidth + PADDING_X * 2), Math.max(MIN_WIDTH, screenWidth - SCREEN_MARGIN * 2));
    const height = lineCount * LINE_HEIGHT + PADDING_Y * 2;
    const x = Math.max(SCREEN_MARGIN, Math.min(screenWidth - SCREEN_MARGIN - width, headX - width / 2));
    const y = Math.max(SCREEN_MARGIN, Math.min(screenHeight - SCREEN_MARGIN - height - TAIL_HEIGHT, headTop - HEAD_GAP - TAIL_HEIGHT - height));
    const tailX = Math.max(x + RADIUS + TAIL_HALF_WIDTH, Math.min(x + width - RADIUS - TAIL_HALF_WIDTH, headX));
    return { x, y, width, height, tailX };
}

interface Wrapped {
    text: string;
    lines: string[];
    width: number;
}

// 펫이 하는 말을 머리 위 말풍선으로 그린다. 말이 떠 있는 시간은 Rust가 정한다(스냅샷의 speech가 사라지면 지운다).
// 스프라이트와 마우스 입력 영역은 바꾸지 않는다.
export class SpeechBubbles {
    // 펫마다 마지막으로 줄을 나눈 글. 같은 글을 프레임마다 다시 나누지 않는다.
    private readonly wrapped = new Map<number, Wrapped>();

    // 말하는 펫이 있어 다음 프레임도 그려야 하면 true를 반환한다.
    draw(context: CanvasRenderingContext2D, frames: PetFrame[], ratio: number): boolean {
        const speaking = frames.filter((frame) => frame.view.speech);
        for (const id of Array.from(this.wrapped.keys())) {
            if (!speaking.some((frame) => frame.view.id === id)) {
                this.wrapped.delete(id);
            }
        }
        if (speaking.length === 0) {
            return false;
        }
        const screenWidth = context.canvas.width / ratio;
        const screenHeight = context.canvas.height / ratio;
        context.save();
        context.setTransform(ratio, 0, 0, ratio, 0, 0);
        context.font = FONT;
        context.textAlign = "left";
        context.textBaseline = "middle";
        for (const frame of speaking) {
            const wrapped = this.wrap(context, frame.view.id, frame.view.speech ?? "");
            if (wrapped.lines.length === 0) {
                continue;
            }
            const box = placeBubble(frame.x, frame.y - frame.view.topHeight, wrapped.width, wrapped.lines.length, screenWidth, screenHeight);
            drawBubble(context, box);
            context.fillStyle = TEXT;
            wrapped.lines.forEach((line, index) => {
                context.fillText(line, box.x + PADDING_X, box.y + PADDING_Y + LINE_HEIGHT * (index + 0.5));
            });
        }
        context.restore();
        return true;
    }

    private wrap(context: CanvasRenderingContext2D, id: number, text: string): Wrapped {
        const cached = this.wrapped.get(id);
        if (cached && cached.text === text) {
            return cached;
        }
        const measure: Measure = (part) => context.measureText(part).width;
        const lines = wrapLines(text, MAX_TEXT_WIDTH, MAX_LINES, measure);
        const wrapped = { text, lines, width: lines.reduce((widest, line) => Math.max(widest, measure(line)), 0) };
        this.wrapped.set(id, wrapped);
        return wrapped;
    }
}

// 둥근 네모와 그 아래 꼬리를 한 도형으로 그린다. 테두리가 꼬리와 몸통 사이에 끊기지 않는다.
function drawBubble(context: CanvasRenderingContext2D, box: BubbleBox): void {
    const { x, y, width, height, tailX } = box;
    const bottom = y + height;
    context.beginPath();
    context.moveTo(x + RADIUS, y);
    context.arcTo(x + width, y, x + width, bottom, RADIUS);
    context.arcTo(x + width, bottom, x, bottom, RADIUS);
    context.lineTo(tailX + TAIL_HALF_WIDTH, bottom);
    context.lineTo(tailX, bottom + TAIL_HEIGHT);
    context.lineTo(tailX - TAIL_HALF_WIDTH, bottom);
    context.arcTo(x, bottom, x, y, RADIUS);
    context.arcTo(x, y, x + width, y, RADIUS);
    context.closePath();
    context.fillStyle = FILL;
    context.fill();
    context.strokeStyle = STROKE;
    context.lineWidth = 1;
    context.stroke();
}
