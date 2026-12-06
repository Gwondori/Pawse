import "@testing-library/jest-dom/vitest";
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { invoke } from "@tauri-apps/api/core";

import PetChat from "./PetChat";
import type { ChatView } from "../types/ai";

const { close } = vi.hoisted(() => ({ close: vi.fn().mockResolvedValue(undefined) }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ close }) }));

const CHAT: ChatView = { pet: "솜이(토끼)", species: "rabbit", ready: true, maxInputChars: 2000, turns: [{ speaker: "user", pet: "솜이(토끼)", text: "어제 한 말" }, { speaker: "pet", pet: "솜이(토끼)", text: "어제 한 답" }] };

afterEach(() => { cleanup(); vi.clearAllMocks(); });

function showChat() {
    return render(<MemoryRouter initialEntries={["/pet-chat?id=7"]}><PetChat /></MemoryRouter>);
}

describe("PetChat", () => {
    it("sends the line to the clicked pet, clears the input and keeps both lines in the history", async () => {
        vi.mocked(invoke).mockImplementation(async (command) => {
            if (command === "get_chat") {
                return CHAT;
            }
            if (command === "send_chat") {
                return { pet: "솜이(토끼)", text: "응, 졸려…" };
            }
            return undefined;
        });
        showChat();
        const input = await screen.findByRole("textbox", { name: "펫에게 할 말" });
        await waitFor(() => expect(input).toHaveAttribute("placeholder", "솜이(토끼)에게 말 걸기"));
        expect(screen.getByRole("button", { name: "보내기" })).toBeDisabled();
        fireEvent.change(input, { target: { value: " 졸려? " } });
        // 한글 조합을 확정하는 Enter는 보내지 않는다.
        expect(fireEvent.keyDown(input, { key: "Enter", keyCode: 229, isComposing: true })).toBe(false);
        expect(invoke).not.toHaveBeenCalledWith("send_chat", expect.anything());
        fireEvent.submit(input.closest("form")!);
        await waitFor(() => expect(input).toHaveValue(""));
        expect(invoke).toHaveBeenCalledWith("send_chat", { id: 7, text: "졸려?" });

        // 지난 대화는 펼쳐야 보인다.
        expect(screen.queryByText("응, 졸려…")).toBeNull();
        fireEvent.click(screen.getByRole("button", { name: "지난 대화 보기" }));
        expect(await screen.findByText("응, 졸려…")).toBeVisible();
        expect(invoke).toHaveBeenCalledWith("set_chat_expanded", { expanded: true });
        expect(screen.getByText("어제 한 답")).toBeVisible();
        expect(screen.getByText("졸려?")).toBeVisible();
    });

    it("keeps the line and shows the reason when no answer comes back", async () => {
        vi.mocked(invoke).mockImplementation(async (command) => {
            if (command === "get_chat") {
                return { ...CHAT, turns: [] };
            }
            throw "업체 서버에 연결하지 못했다";
        });
        showChat();
        const input = await screen.findByRole("textbox", { name: "펫에게 할 말" });
        await waitFor(() => expect(input).toBeEnabled());
        fireEvent.change(input, { target: { value: "안녕" } });
        fireEvent.submit(input.closest("form")!);
        expect(await screen.findByText("업체 서버에 연결하지 못했다")).toBeVisible();
        expect(input).toHaveValue("안녕");
        await waitFor(() => expect(input).toBeEnabled());
    });

    it("closes on Escape and cannot send before a key and a model are set", async () => {
        vi.mocked(invoke).mockImplementation(async (command) => command === "get_chat" ? { ...CHAT, ready: false } : undefined);
        showChat();
        expect(await screen.findByText("설정의 AI 탭에서 키와 모델을 정해야 말을 걸 수 있다.")).toBeVisible();
        expect(screen.getByRole("textbox", { name: "펫에게 할 말" })).toBeDisabled();
        fireEvent.keyDown(window, { key: "Escape" });
        await waitFor(() => expect(close).toHaveBeenCalled());
    });
});
