import "@testing-library/jest-dom/vitest";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MantineProvider } from "@mantine/core";
import { invoke } from "@tauri-apps/api/core";

import AiPanel from "./AiPanel";
import type { AiView, Direction } from "../../types/ai";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const EMPTY: AiView = {
    provider: "claude",
    providers: [{ id: "claude", label: "Claude (Anthropic)", consoleUrl: "https://platform.claude.com" }],
    hasKey: false,
    model: null,
    models: [],
    modelsError: null,
    extraPrompt: "",
    maxPromptChars: 2000,
    ready: false,
    turnCount: 0,
    memoryError: null,
    filePath: "/test/ai.json",
    memoryPath: "/test/conversation.json",
    saveError: null,
    direction: {
        enabled: false,
        intervalSeconds: 120,
        dailyLimit: 300,
        speakFirst: true,
        speakGapMinutes: 10,
        intervalRange: [60, 900],
        dailyLimitRange: [10, 2000],
        speakGapRange: [1, 240],
        unavailable: null,
        halted: null,
        idleSeconds: 300,
    },
    usage: { version: 1, day: "2026-12-05", today: { chats: 0, plans: 0, tokens: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0 } }, since: "", total: { chats: 0, plans: 0, tokens: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0 } } },
};
const MODELS = [{ id: "model-a", name: "Model A" }, { id: "model-b", name: "Model B" }];

beforeAll(() => {
    Object.defineProperty(window, "matchMedia", { writable: true, value: vi.fn().mockImplementation(() => ({ matches: false, addEventListener: vi.fn(), removeEventListener: vi.fn() })) });
    vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
});

afterEach(() => {
    cleanup();
    vi.mocked(invoke).mockReset();
});

function showPanel() {
    return render(<MantineProvider env="test"><AiPanel /></MantineProvider>);
}

describe("AiPanel", () => {
    it("sends a new key to be checked and never shows a stored key", async () => {
        const mock = vi.mocked(invoke);
        let wrong = true;
        mock.mockImplementation(async (command) => {
            if (command === "set_ai_key") {
                if (wrong) {
                    throw "API 키가 올바르지 않다";
                }
                return { ...EMPTY, hasKey: true, models: MODELS };
            }
            return EMPTY;
        });
        showPanel();
        const input = await screen.findByLabelText("API 키");
        expect(screen.getByText("없음")).toBeVisible();
        expect(screen.getByRole("button", { name: "확인하고 저장" })).toBeDisabled();
        fireEvent.change(input, { target: { value: "sk-wrong" } });
        fireEvent.click(screen.getByRole("button", { name: "확인하고 저장" }));
        expect(await screen.findByText("API 키가 올바르지 않다")).toBeVisible();
        // 틀린 키는 고쳐 적을 수 있게 입력란에 남긴다.
        expect(input).toHaveValue("sk-wrong");

        wrong = false;
        fireEvent.change(input, { target: { value: "sk-good" } });
        fireEvent.click(screen.getByRole("button", { name: "확인하고 저장" }));
        expect(await screen.findByText("키체인에 있음")).toBeVisible();
        expect(mock).toHaveBeenCalledWith("set_ai_key", { key: "sk-good" });
        // 저장한 뒤에는 입력란을 치우고, 방금 받은 목록이 있으므로 다시 받지 않는다.
        expect(screen.queryByLabelText("API 키")).toBeNull();
        expect(screen.queryByDisplayValue("sk-good")).toBeNull();
        expect(mock).not.toHaveBeenCalledWith("refresh_ai_models", undefined);
    });

    it("fetches the model list once when a key exists and shows why it could not", async () => {
        const mock = vi.mocked(invoke);
        mock.mockImplementation(async (command) => {
            if (command === "refresh_ai_models") {
                return { ...EMPTY, hasKey: true, model: MODELS[1], modelsError: "업체 서버에 연결하지 못했다" };
            }
            return { ...EMPTY, hasKey: true, model: MODELS[1] };
        });
        showPanel();
        expect(await screen.findByText("업체 서버에 연결하지 못했다")).toBeVisible();
        expect(mock.mock.calls.filter(([command]) => command === "refresh_ai_models")).toHaveLength(1);
        // 목록을 받지 못해도 고른 모델은 그대로 보인다.
        expect(screen.getByRole("textbox", { name: "모델" })).toHaveValue("Model B");
    });

    it("saves the extra prompt only when it changed and clears the memory after a confirmation", async () => {
        const mock = vi.mocked(invoke);
        const ready: AiView = { ...EMPTY, hasKey: true, model: MODELS[0], models: MODELS, ready: true, extraPrompt: "반말로", turnCount: 6 };
        mock.mockImplementation(async (command, args) => {
            if (command === "set_ai_prompt") {
                return { ...ready, extraPrompt: (args as { text: string }).text.trim() };
            }
            if (command === "clear_ai_memory") {
                return { ...ready, turnCount: 0 };
            }
            return ready;
        });
        showPanel();
        const prompt = await screen.findByRole("textbox", { name: "추가 프롬프트" });
        expect(prompt).toHaveValue("반말로");
        expect(screen.getByRole("button", { name: "프롬프트 저장" })).toBeDisabled();
        fireEvent.change(prompt, { target: { value: "존댓말로 " } });
        fireEvent.click(screen.getByRole("button", { name: "프롬프트 저장" }));
        await waitFor(() => expect(mock).toHaveBeenCalledWith("set_ai_prompt", { text: "존댓말로 " }));
        await waitFor(() => expect(screen.getByRole("button", { name: "프롬프트 저장" })).toBeDisabled());

        expect(screen.getByText("기억하는 대화: 6차례")).toBeVisible();
        fireEvent.click(screen.getByRole("button", { name: "기억 지우기" }));
        expect(mock).not.toHaveBeenCalledWith("clear_ai_memory", undefined);
        fireEvent.click(await screen.findByRole("button", { name: "지우기" }));
        expect(await screen.findByText("기억하는 대화: 0차례")).toBeVisible();
        expect(mock).toHaveBeenCalledWith("clear_ai_memory", undefined);
    });

    it("turns directing on at once and sends a number only when it is finished and in range", async () => {
        const mock = vi.mocked(invoke);
        let view: AiView = { ...EMPTY, hasKey: true, model: MODELS[0], models: MODELS, ready: true };
        mock.mockImplementation(async (command, args) => {
            if (command === "set_ai_direction") {
                view = { ...view, direction: { ...view.direction, ...(args as { direction: Direction }).direction } };
            }
            return view;
        });
        showPanel();
        const toggle = await screen.findByRole("switch", { name: "AI가 펫들의 할 일을 짠다" });
        expect(toggle).not.toBeChecked();
        fireEvent.click(toggle);
        const sent: Direction = { enabled: true, intervalSeconds: 120, dailyLimit: 300, speakFirst: true, speakGapMinutes: 10 };
        await waitFor(() => expect(mock).toHaveBeenCalledWith("set_ai_direction", { direction: sent }));
        await waitFor(() => expect(screen.getByRole("switch", { name: "AI가 펫들의 할 일을 짠다" })).toBeChecked());

        // 입력하는 동안에는 보내지 않고, 칸을 벗어날 때 보낸다.
        const interval = screen.getByRole("textbox", { name: "계획을 받는 간격" });
        expect(interval).toHaveValue("120 초");
        expect(screen.getByText(/8시간에 약 240번 받는다/)).toBeVisible();
        fireEvent.change(interval, { target: { value: "300" } });
        expect(mock.mock.calls.filter(([command]) => command === "set_ai_direction")).toHaveLength(1);
        fireEvent.blur(interval);
        await waitFor(() => expect(mock).toHaveBeenCalledWith("set_ai_direction", { direction: { ...sent, intervalSeconds: 300 } }));
        expect(await screen.findByText(/8시간에 약 96번 받는다/)).toBeVisible();

        // 범위를 벗어난 값은 보내지 않고 전 값으로 되돌린다.
        fireEvent.change(interval, { target: { value: "5" } });
        fireEvent.blur(interval);
        await waitFor(() => expect(interval).toHaveValue("300 초"));
        expect(mock.mock.calls.filter(([command]) => command === "set_ai_direction")).toHaveLength(2);

        // 먼저 말 걸기를 끄면 그 간격은 고칠 수 없다.
        fireEvent.click(screen.getByRole("switch", { name: "펫이 먼저 말을 건넨다" }));
        await waitFor(() => expect(mock).toHaveBeenCalledWith("set_ai_direction", { direction: { ...sent, intervalSeconds: 300, speakFirst: false } }));
        await waitFor(() => expect(screen.getByRole("textbox", { name: "먼저 말을 건네는 간격" })).toBeDisabled());
    });

    it("shows why directing cannot run and how much has been used", async () => {
        const mock = vi.mocked(invoke);
        const tokens = { input: 12345, output: 6789, cacheRead: 90000, cacheWrite: 1200 };
        const used: AiView = {
            ...EMPTY,
            hasKey: true,
            model: MODELS[1],
            models: MODELS,
            ready: true,
            direction: { ...EMPTY.direction, enabled: true, unavailable: "고른 모델이 답을 정해진 모양으로 주지 않는다", halted: "API 키가 올바르지 않다." },
            usage: { version: 1, day: "2026-12-05", today: { chats: 2, plans: 37, tokens }, since: "2026-12-01", total: { chats: 9, plans: 400, tokens } },
        };
        mock.mockResolvedValue(used);
        showPanel();
        expect(await screen.findByText("고른 모델이 답을 정해진 모양으로 주지 않는다")).toBeVisible();
        expect(screen.getByText(/API 키가 올바르지 않다\. 아래 설정이나 키, 모델을 바꾸면 다시 해 본다\./)).toBeVisible();
        // 쓸 수 없는 모델이어도 켜 둔 것을 끌 수는 있다.
        expect(screen.getByRole("switch", { name: "AI가 펫들의 할 일을 짠다" })).toBeEnabled();
        expect(screen.getByText(/오늘 37번 받았다/)).toBeVisible();
        expect(screen.getByText("오늘(2026-12-05): 대화 2번, 계획 37번 · 입력 12,345 · 캐시 읽기 90,000 · 캐시 쓰기 1,200 · 출력 6,789 토큰")).toBeVisible();
        expect(screen.getByText(/^2026-12-01부터: 대화 9번, 계획 400번/)).toBeVisible();
    });

    it("keeps directing off until a key and a model are set", async () => {
        vi.mocked(invoke).mockResolvedValue(EMPTY);
        showPanel();
        expect(await screen.findByRole("switch", { name: "AI가 펫들의 할 일을 짠다" })).toBeDisabled();
        expect(screen.getByText("키와 모델을 먼저 정해야 켤 수 있다.")).toBeVisible();
        expect(screen.getByText("아직 보낸 요청이 없다.")).toBeVisible();
    });
});
