import { describe, expect, it } from "vitest";

import {
    ADHOC_IDENTITY,
    IDENTITY_VAR,
    parseDeveloperIds,
    parseNotaryResult,
    parseSignature,
    pickSigningIdentity,
    tauriSigningArgs,
    usesCertificate
} from "./macos.mjs";

// security find-identity -v -p codesigning 출력 모양
const ONLY_DEVELOPMENT = [
    "  1) 0123456789ABCDEF0123456789ABCDEF01234567 \"Apple Development: Someone (AAAAAAAAAA)\"",
    "     1 valid identities found",
    ""
].join("\n");

const WITH_DEVELOPER_ID = [
    "  1) 0123456789ABCDEF0123456789ABCDEF01234567 \"Apple Development: Someone (AAAAAAAAAA)\"",
    "  2) 89ABCDEF0123456789ABCDEF0123456789ABCDEF \"Developer ID Application: Someone (BBBBBBBBBB)\"",
    "     2 valid identities found",
    ""
].join("\n");

// v0.2.0 dmg 안 앱의 codesign --display --verbose=2 출력(링커 서명만 있는 경우)
const LINKER_SIGNED = [
    "Executable=/Volumes/pawse/pawse.app/Contents/MacOS/pawse",
    "Identifier=pawse-e4ab99e7a10c5c00",
    "Format=app bundle with Mach-O thin (arm64)",
    "CodeDirectory v=20400 size=193144 flags=0x20002(adhoc,linker-signed) hashes=6032+0 location=embedded",
    "Signature=adhoc",
    "Info.plist=not bound",
    "TeamIdentifier=not set",
    "Sealed Resources=none",
    "Internal requirements=none"
].join("\n");

const DEVELOPER_ID_SIGNED = [
    "Executable=/Volumes/pawse/pawse.app/Contents/MacOS/pawse",
    "Identifier=com.pawse.app",
    "CodeDirectory v=20500 size=193144 flags=0x10000(runtime) hashes=6032+7 location=embedded",
    "Signature size=9000",
    "Authority=Developer ID Application: Someone (BBBBBBBBBB)",
    "Authority=Developer ID Certification Authority",
    "Authority=Apple Root CA",
    "Timestamp=10 Nov 2026 at 12:00:00",
    "TeamIdentifier=BBBBBBBBBB"
].join("\n");

describe("parseDeveloperIds", () => {
    it("ignores development certificates", () => {
        expect(parseDeveloperIds(ONLY_DEVELOPMENT)).toEqual([]);
    });

    it("finds a Developer ID Application certificate", () => {
        expect(parseDeveloperIds(WITH_DEVELOPER_ID)).toEqual(["Developer ID Application: Someone (BBBBBBBBBB)"]);
    });
});

describe("pickSigningIdentity", () => {
    it("falls back to the ad-hoc signature when no Developer ID is present", () => {
        expect(pickSigningIdentity({}, ONLY_DEVELOPMENT)).toBe(null);
        expect(pickSigningIdentity({}, "")).toBe(null);
    });

    it("picks the only Developer ID", () => {
        expect(pickSigningIdentity({}, WITH_DEVELOPER_ID)).toBe("Developer ID Application: Someone (BBBBBBBBBB)");
    });

    it("lets the environment choose", () => {
        expect(pickSigningIdentity({ [IDENTITY_VAR]: "-" }, WITH_DEVELOPER_ID)).toBe(ADHOC_IDENTITY);
    });

    it("refuses to guess between two Developer IDs", () => {
        const two = WITH_DEVELOPER_ID.replace(
            "     2 valid",
            "  3) FEDCBA9876543210FEDCBA9876543210FEDCBA98 \"Developer ID Application: Other (CCCCCCCCCC)\"\n     3 valid"
        );

        expect(() => pickSigningIdentity({}, two)).toThrow(new RegExp(IDENTITY_VAR));
    });
});

describe("usesCertificate", () => {
    it("tells a certificate from the ad-hoc signature", () => {
        expect(usesCertificate("Developer ID Application: Someone (BBBBBBBBBB)")).toBe(true);
        expect(usesCertificate(ADHOC_IDENTITY)).toBe(false);
        expect(usesCertificate(null)).toBe(false);
    });
});

describe("tauriSigningArgs", () => {
    it("leaves the config alone without a certificate", () => {
        expect(tauriSigningArgs(null)).toEqual([]);
    });

    it("overrides the signing identity through --config", () => {
        const [flag, json] = tauriSigningArgs("Developer ID Application: Someone (BBBBBBBBBB)");

        expect(flag).toBe("--config");
        expect(JSON.parse(json)).toEqual({
            bundle: { macOS: { signingIdentity: "Developer ID Application: Someone (BBBBBBBBBB)" } }
        });
    });
});

describe("parseSignature", () => {
    it("recognizes the linker-only signature of the broken releases", () => {
        expect(parseSignature(LINKER_SIGNED)).toEqual({ adhoc: true, authority: null, team: null, runtime: false });
    });

    it("reads a Developer ID signature", () => {
        expect(parseSignature(DEVELOPER_ID_SIGNED)).toEqual({
            adhoc: false,
            authority: "Developer ID Application: Someone (BBBBBBBBBB)",
            team: "BBBBBBBBBB",
            runtime: true
        });
    });
});

describe("parseNotaryResult", () => {
    it("reads the final JSON line", () => {
        const text = "Conducting pre-submission checks...\n{\"id\":\"abc\",\"status\":\"Accepted\",\"message\":\"ok\"}\n";
        expect(parseNotaryResult(text)).toEqual({ id: "abc", status: "Accepted" });
    });

    it("reports nothing when there is no JSON", () => {
        expect(parseNotaryResult("Error: No Keychain password item found for profile: pawse\n")).toEqual({
            id: null,
            status: null
        });
    });
});
