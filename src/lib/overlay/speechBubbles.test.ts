import { describe, expect, it } from "vitest";

import { SpeechBubbles, placeBubble, wrapLines } from "./speechBubbles";
import type { PetFrame } from "./motion";

// 글자 하나를 10px로 센다.
const measure = (text: string) => Array.from(text).length * 10;

describe("wrapLines", () => {
    it("breaks between words and keeps short text on one line", () => {
        expect(wrapLines("안녕 반가워", 100, 8, measure)).toEqual(["안녕 반가워"]);
        expect(wrapLines("오늘은 날씨가 참 좋아서 산책하고 싶어", 100, 8, measure)).toEqual(["오늘은 날씨가 참", "좋아서 산책하고", "싶어"]);
    });

    it("breaks a word that is longer than a line by letters, without splitting an emoji", () => {
        expect(wrapLines("가나다라마바사아자차카타", 50, 8, measure)).toEqual(["가나다라마", "바사아자차", "카타"]);
        expect(wrapLines("짧은 가나다라마바사", 50, 8, measure)).toEqual(["짧은", "가나다라마", "바사"]);
        expect(wrapLines("🐇🐇🐇", 20, 8, measure)).toEqual(["🐇🐇", "🐇"]);
    });

    it("keeps the writer's line breaks and drops empty lines and extra spaces", () => {
        expect(wrapLines("첫 줄\n\n  둘째   줄  ", 100, 8, measure)).toEqual(["첫 줄", "둘째 줄"]);
        expect(wrapLines("   ", 100, 8, measure)).toEqual([]);
    });

    it("cuts text past the line limit and ends it with an ellipsis that still fits", () => {
        expect(wrapLines("하나 둘 셋 넷 다섯", 30, 3, measure)).toEqual(["하나", "둘 셋", "넷…"]);
        expect(wrapLines("가나다라마바사아자차", 50, 1, measure)).toEqual(["가나다라…"]);
    });
});

describe("placeBubble", () => {
    it("sits centered above the head with the tail pointing at it", () => {
        const box = placeBubble(500, 300, 100, 2, 1000, 800);
        expect(box).toMatchObject({ x: 438, width: 124, height: 54, tailX: 500 });
        // 꼬리 끝이 머리 꼭대기 바로 위에 온다.
        expect(box.y + box.height + 7).toBe(297);
    });

    it("stays inside the screen and keeps the tail on the bubble", () => {
        const left = placeBubble(10, 300, 200, 1, 1000, 800);
        expect(left.x).toBe(6);
        expect(left.tailX).toBe(6 + 12 + 6);
        const right = placeBubble(995, 300, 200, 1, 1000, 800);
        expect(right.x + right.width).toBe(994);
        expect(right.tailX).toBe(994 - 12 - 6);
        expect(placeBubble(500, 20, 100, 3, 1000, 800).y).toBe(6);
        // 화면보다 넓은 글은 화면 폭에 맞춘다.
        expect(placeBubble(100, 300, 400, 1, 200, 800)).toMatchObject({ x: 6, width: 188 });
    });
});

// 그리기 호출을 받아 적는 가짜 2D 컨텍스트. 글자 하나를 10px로 잰다.
function fakeContext(width: number, height: number) {
    const texts: { text: string; x: number; y: number }[] = [];
    const calls: string[] = [];
    const note = (name: string) => () => { calls.push(name); };
    const context = {
        canvas: { width, height },
        font: "",
        textAlign: "",
        textBaseline: "",
        fillStyle: "",
        strokeStyle: "",
        lineWidth: 0,
        save: note("save"),
        restore: note("restore"),
        setTransform: note("setTransform"),
        beginPath: note("beginPath"),
        moveTo: note("moveTo"),
        lineTo: note("lineTo"),
        arcTo: note("arcTo"),
        closePath: note("closePath"),
        fill: note("fill"),
        stroke: note("stroke"),
        measureText: (text: string) => ({ width: measure(text) }),
        fillText: (text: string, x: number, y: number) => { texts.push({ text, x, y }); },
    };
    return { context: context as unknown as CanvasRenderingContext2D, texts, calls };
}

function frame(id: number, speech: string | null): PetFrame {
    return {
        view: { id, name: null, nameVisible: false, topHeight: 60, species: "rabbit", x: 500, y: 400, size: 80, furColor: 0xffffff, pattern: "solid", facing: 1, pose: "idle", outro: false, speech },
        x: 500, y: 400, scaleX: 1,
    };
}

describe("SpeechBubbles", () => {
    it("draws a bubble with the wrapped lines only for pets that are speaking", () => {
        const bubbles = new SpeechBubbles();
        const { context, texts, calls } = fakeContext(2000, 1600);
        expect(bubbles.draw(context, [frame(1, null)], 2)).toBe(false);
        expect(calls).toEqual([]);

        const line = "오늘은 날씨가 참 좋아서 같이 산책하고 싶어";
        expect(bubbles.draw(context, [frame(1, line), frame(2, null)], 2)).toBe(true);
        // 240px(스물네 글자) 안에 다 들어가므로 한 줄이다. 머리 꼭대기(340) 위에 놓인다.
        expect(texts).toEqual([{ text: line, x: 500 - 240 / 2, y: 340 - 3 - 7 - 9 - 9 }]);
        expect(calls.filter((name) => name === "fill")).toHaveLength(1);
        expect(calls[0]).toBe("save");
        expect(calls[calls.length - 1]).toBe("restore");

        // 말이 끝나면 더 그리지 않는다.
        expect(bubbles.draw(context, [frame(1, null), frame(2, null)], 2)).toBe(false);
    });

    it("wraps a long line and follows a new line right away", () => {
        const bubbles = new SpeechBubbles();
        const { context, texts } = fakeContext(1000, 800);
        bubbles.draw(context, [frame(1, "가".repeat(30))], 1);
        expect(texts.map((entry) => entry.text)).toEqual(["가".repeat(24), "가".repeat(6)]);
        texts.length = 0;
        bubbles.draw(context, [frame(1, "응")], 1);
        expect(texts.map((entry) => entry.text)).toEqual(["응"]);
    });
});
