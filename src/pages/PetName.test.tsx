import "@testing-library/jest-dom/vitest";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MantineProvider } from "@mantine/core";
import { MemoryRouter } from "react-router-dom";
import { invoke } from "@tauri-apps/api/core";

import PetName from "./PetName";

const { close } = vi.hoisted(() => ({ close: vi.fn().mockResolvedValue(undefined) }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ close }) }));

beforeAll(() => {
    Object.defineProperty(window, "matchMedia", { writable: true, value: vi.fn().mockImplementation(() => ({ matches: false, addEventListener: vi.fn(), removeEventListener: vi.fn() })) });
});

afterEach(() => { cleanup(); vi.clearAllMocks(); });

function showName() {
    return render(<MantineProvider env="test"><MemoryRouter initialEntries={["/pet-name?id=7"]}><PetName /></MemoryRouter></MantineProvider>);
}

describe("PetName", () => {
    it("creates no automatic name and saves the user's name for the clicked pet", async () => {
        vi.mocked(invoke).mockImplementation(async (command) => command === "get_pet_name" ? { name: null, familyId: null, species: "rabbit", maxNameChars: 32 } : undefined);
        showName();
        const input = await screen.findByRole("textbox", { name: "펫 이름" });
        expect(input).toHaveValue("");
        expect(screen.getByRole("button", { name: "저장" })).toBeDisabled();
        fireEvent.change(input, { target: { value: "솜이" } });
        expect(fireEvent.keyDown(input, { key: "Enter", keyCode: 229, isComposing: true })).toBe(false);
        expect(invoke).not.toHaveBeenCalledWith("name_pet", expect.anything());
        fireEvent.submit(input.closest("form")!);
        await waitFor(() => expect(close).toHaveBeenCalled());
        expect(invoke).toHaveBeenCalledWith("name_pet", { id: 7, name: "솜이" });
    });

    it("renames a remembered pet by family identity even after it leaves and keeps failed input", async () => {
        vi.mocked(invoke).mockImplementation(async (command) => {
            if (command === "get_pet_name") {
                return { name: "솜이", familyId: 81, species: "rabbit", maxNameChars: 32 };
            }
            throw "저장 실패";
        });
        showName();
        const input = await screen.findByRole("textbox", { name: "펫 이름" });
        fireEvent.change(input, { target: { value: "모찌" } });
        fireEvent.submit(input.closest("form")!);
        expect(await screen.findByText("저장 실패")).toBeVisible();
        expect(input).toHaveValue("모찌");
        expect(close).not.toHaveBeenCalled();
        expect(invoke).toHaveBeenCalledWith("rename_family", { id: 81, name: "모찌" });
    });
});
