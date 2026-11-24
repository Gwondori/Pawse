import type { PetFrame } from "./motion";

const LINGER_MS = 900;
const FADE_MS = 250;
const FONT = '12px system-ui, -apple-system, "Segoe UI", sans-serif';
const HEIGHT = 26;
const PADDING = 10;
const SCREEN_MARGIN = 6;
const HEAD_GAP = 6;
const MAX_WIDTH = 260;

// 이름표만 보조 레이어에 그린다. 스프라이트와 마우스 입력 영역은 바꾸지 않는다.
export class NameTags {
    private readonly lastActive = new Map<number, number>();

    // 커서가 떠난 뒤 잠깐 유지하고 흐리게 지운다. 사라진 펫·지운 이름은 바로 지운다.
    visible(frames: PetFrame[], now: number): { frame: PetFrame; opacity: number }[] {
        const present = new Set(frames.filter((frame) => frame.view.name !== null).map((frame) => frame.view.id));
        for (const id of this.lastActive.keys()) {
            if (!present.has(id)) {
                this.lastActive.delete(id);
            }
        }
        const result: { frame: PetFrame; opacity: number }[] = [];
        for (const frame of frames) {
            if (!frame.view.name) {
                continue;
            }
            if (frame.view.nameVisible) {
                this.lastActive.set(frame.view.id, now);
            }
            const last = this.lastActive.get(frame.view.id);
            if (last === undefined) {
                continue;
            }
            const remaining = LINGER_MS - (now - last);
            if (remaining <= 0) {
                this.lastActive.delete(frame.view.id);
                continue;
            }
            result.push({ frame, opacity: Math.min(1, remaining / FADE_MS) });
        }
        return result;
    }

    draw(context: CanvasRenderingContext2D, frames: PetFrame[], ratio: number, now: number): boolean {
        const tags = this.visible(frames, now);
        const screenWidth = context.canvas.width / ratio;
        const screenHeight = context.canvas.height / ratio;
        context.save();
        context.setTransform(ratio, 0, 0, ratio, 0, 0);
        context.font = FONT;
        context.textAlign = "center";
        context.textBaseline = "middle";
        for (const { frame, opacity } of tags) {
            const available = Math.max(0, Math.min(MAX_WIDTH, screenWidth - SCREEN_MARGIN * 2) - PADDING * 2);
            const letters = Array.from(frame.view.name ?? "");
            let name = letters.join("");
            while (letters.length > 0 && context.measureText(name).width > available) {
                letters.pop();
                name = `${letters.join("")}…`;
            }
            const width = Math.min(screenWidth - SCREEN_MARGIN * 2, context.measureText(name).width + PADDING * 2);
            const x = Math.max(SCREEN_MARGIN, Math.min(screenWidth - SCREEN_MARGIN - width, frame.x - width / 2));
            const y = Math.max(SCREEN_MARGIN, Math.min(screenHeight - SCREEN_MARGIN - HEIGHT, frame.y - frame.view.topHeight - HEAD_GAP - HEIGHT));
            context.globalAlpha = opacity;
            context.fillStyle = "rgba(35, 38, 43, 0.88)";
            context.beginPath();
            context.roundRect(x, y, width, HEIGHT, HEIGHT / 2);
            context.fill();
            context.fillStyle = "#ffffff";
            context.fillText(name, x + width / 2, y + HEIGHT / 2);
        }
        context.restore();
        return tags.length > 0;
    }
}
