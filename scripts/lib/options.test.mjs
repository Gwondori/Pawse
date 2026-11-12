import { describe, expect, it } from "vitest";

import { CONTEXT_VAR, NOTARY_VAR, parseArguments } from "./options.mjs";

describe("parseArguments", () => {
    it("builds but does not upload by default", () => {
        const options = parseArguments([], {});

        expect(options.build).toBe(true);
        expect(options.upload).toBe(false);
    });

    it("uploads only when asked to", () => {
        expect(parseArguments(["--upload"], {}).upload).toBe(true);
    });

    it("can publish without building again", () => {
        const options = parseArguments(["--upload", "--no-build"], {});

        expect(options.build).toBe(false);
        expect(options.upload).toBe(true);
    });

    it("splits the target list", () => {
        expect(parseArguments(["--targets", "macos, linux"], {}).targets).toEqual(
            ["macos", "linux"]
        );
    });

    it("takes the docker context from the environment", () => {
        const options = parseArguments([], { [CONTEXT_VAR]: "colima-rosetta" });

        expect(options.dockerContext).toBe("colima-rosetta");
    });

    it("lets the flag win over the environment", () => {
        const options = parseArguments(
            ["--docker-context", "desktop-linux"],
            { [CONTEXT_VAR]: "colima-rosetta" }
        );

        expect(options.dockerContext).toBe("desktop-linux");
    });

    it("takes the notary profile from the flag or the environment", () => {
        expect(parseArguments([], {}).notaryProfile).toBe(null);
        expect(parseArguments([], { [NOTARY_VAR]: "pawse" }).notaryProfile).toBe("pawse");
        expect(
            parseArguments(["--notary-profile", "other"], { [NOTARY_VAR]: "pawse" }).notaryProfile
        ).toBe("other");
    });

    it("rejects an unknown option", () => {
        expect(() => parseArguments(["--nope"], {})).toThrow(/unknown option/);
    });

    it("no longer accepts --no-upload, which is now the default", () => {
        expect(() => parseArguments(["--no-upload"], {})).toThrow(/unknown option/);
    });
});
