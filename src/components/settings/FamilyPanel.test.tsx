import "@testing-library/jest-dom/vitest";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MantineProvider } from "@mantine/core";
import { invoke } from "@tauri-apps/api/core";

import FamilyPanel from "./FamilyPanel";
import type { FamilyView } from "../../types/family";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const FAMILY: FamilyView = {
    members: [{ id: 10, name: "솜이", species: "rabbit", present: true, departing: false }],
    filePath: "/test/family.json",
    loadError: null,
    maxNameChars: 32,
};

beforeAll(() => {
    Object.defineProperty(window, "matchMedia", { writable: true, value: vi.fn().mockImplementation(() => ({ matches: false, addEventListener: vi.fn(), removeEventListener: vi.fn() })) });
    vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
});

afterEach(() => {
    cleanup();
    vi.mocked(invoke).mockReset();
});

function showPanel() {
    return render(<MantineProvider env="test"><FamilyPanel /></MantineProvider>);
}

describe("FamilyPanel", () => {
    it("keeps the draft and save error while presence is refreshed, then renames the same member", async () => {
        const mock = vi.mocked(invoke);
        let fail = true;
        mock.mockImplementation(async (command) => {
            if (command === "rename_family") {
                if (fail) {
                    throw "파일에 쓸 수 없다";
                }
                return undefined;
            }
            return FAMILY;
        });
        showPanel();
        fireEvent.click(await screen.findByRole("button", { name: "이름 바꾸기" }));
        const input = screen.getByRole("textbox", { name: "펫 이름" });
        fireEvent.change(input, { target: { value: "모찌 🐇" } });
        fireEvent(window, new Event("focus"));
        await waitFor(() => expect(mock.mock.calls.filter(([command]) => command === "get_family").length).toBeGreaterThan(1));
        expect(input).toHaveValue("모찌 🐇");
        fireEvent.click(screen.getByRole("button", { name: "저장" }));
        expect(await screen.findByText("파일에 쓸 수 없다")).toBeVisible();
        fireEvent(window, new Event("focus"));
        await waitFor(() => expect(screen.getByText("파일에 쓸 수 없다")).toBeVisible());
        expect(input).toHaveValue("모찌 🐇");
        fail = false;
        fireEvent.click(screen.getByRole("button", { name: "저장" }));
        await waitFor(() => expect(screen.queryByRole("textbox")).not.toBeInTheDocument());
        expect(mock).toHaveBeenCalledWith("rename_family", { id: 10, name: "모찌 🐇" });
    });

    it("forgets a member only after the user chooses the confirmation button", async () => {
        const mock = vi.mocked(invoke);
        mock.mockResolvedValue(FAMILY);
        showPanel();
        fireEvent.click(await screen.findByRole("button", { name: "지우기" }));
        expect(mock).not.toHaveBeenCalledWith("forget_family", expect.anything());
        fireEvent.click(screen.getByRole("button", { name: "기억 지우기" }));
        await waitFor(() => expect(mock).toHaveBeenCalledWith("forget_family", { id: 10 }));
    });

    it("shows a file read error without claiming the family is empty", async () => {
        vi.mocked(invoke).mockResolvedValue({ ...FAMILY, members: [], loadError: "파일 형식을 읽을 수 없다" });
        showPanel();
        expect(await screen.findByText(/파일 형식을 읽을 수 없다/)).toBeVisible();
        expect(screen.queryByText(/아직 기억하는 식구가 없다/)).not.toBeInTheDocument();
    });
});
