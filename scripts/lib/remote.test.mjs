import { describe, expect, it } from "vitest";

import { apiBase, parseRemote } from "./remote.mjs";

describe("parseRemote", () => {
    it("parses an https remote", () => {
        expect(parseRemote("https://git.example.org/Public/my-app.git")).toEqual({
            origin: "https://git.example.org",
            owner: "Public",
            repo: "my-app"
        });
    });

    it("keeps a custom port", () => {
        const remote = parseRemote("https://git.example.org:3000/Public/my-app");

        expect(remote.origin).toBe("https://git.example.org:3000");
        expect(remote.repo).toBe("my-app");
    });

    it("converts an scp style remote to https", () => {
        expect(parseRemote("git@git.example.org:Public/my-app.git")).toEqual({
            origin: "https://git.example.org",
            owner: "Public",
            repo: "my-app"
        });
    });

    it("parses an ssh url with a port", () => {
        const remote = parseRemote("ssh://git@git.example.org:2222/Public/my-app.git");

        expect(remote.origin).toBe("https://git.example.org");
        expect(remote.owner).toBe("Public");
    });

    it("rejects a remote without a repository path", () => {
        expect(() => parseRemote("https://git.example.org/")).toThrow(/no repository/);
    });
});

describe("apiBase", () => {
    it("builds the repository's API address", () => {
        expect(apiBase(parseRemote("https://git.example.org:3000/Public/my-app.git"))).toBe("https://git.example.org:3000/api/v1/repos/Public/my-app");
    });
});
