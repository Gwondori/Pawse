import { describe, expect, it } from "vitest";

import { mirrorReleases, normalizeBody, planMirror } from "./mirror.mjs";

const HOUR = 3_600_000;
const NOW = 100 * HOUR;
const SETTLE = 300_000;

function sourceRelease(tag, overrides = {}) {
    return {
        tag,
        name: tag.slice(1),
        body: `notes for ${tag}`,
        prerelease: false,
        createdAt: NOW - 10 * HOUR,
        assets: [{ name: `app_${tag}.dmg`, size: 100, url: `https://git.example.org/files/app_${tag}.dmg` }],
        ...overrides
    };
}

/** 원본 릴리스를 그대로 옮긴 미러 릴리스. */
function mirrored(release, id, overrides = {}) {
    return {
        id,
        tag: release.tag,
        name: release.name,
        body: release.body,
        prerelease: release.prerelease,
        draft: false,
        uploadUrl: `https://uploads.example.org/${id}`,
        assets: release.assets.map((asset, index) => ({ id: id * 10 + index, name: asset.name, size: asset.size, complete: true })),
        ...overrides
    };
}

function plan(source, target) {
    return planMirror(source, target, { now: NOW, settleMs: SETTLE });
}

describe("normalizeBody", () => {
    it("treats line endings and outer whitespace as the same text", () => {
        expect(normalizeBody("a\r\nb\r\n")).toBe("a\nb");
        expect(normalizeBody("\na\nb  ")).toBe("a\nb");
        expect(normalizeBody(null)).toBe("");
    });
});

describe("planMirror", () => {
    it("creates the releases the mirror lacks, oldest first, with all their files", () => {
        const older = sourceRelease("v0.1.0", { createdAt: NOW - 50 * HOUR });
        const newer = sourceRelease("v0.2.0", { createdAt: NOW - 20 * HOUR });

        const result = plan([newer, older], []);

        expect(result.releases.map((entry) => entry.tag)).toEqual(["v0.1.0", "v0.2.0"]);
        expect(result.releases[0]).toMatchObject({
            existing: null,
            create: { name: "0.1.0", body: "notes for v0.1.0", prerelease: false },
            uploadAssets: older.assets,
            publish: true
        });
        expect(result.removeReleases).toEqual([]);
    });

    it("has nothing to do when the mirror already matches", () => {
        const release = sourceRelease("v0.1.0", { body: "line one\r\nline two\r\n" });
        const copy = mirrored(release, 1, { body: "line one\nline two" });

        expect(plan([release], [copy])).toEqual({ waiting: [], releases: [], removeReleases: [] });
    });

    it("updates a title, notes or prerelease flag that changed", () => {
        const release = sourceRelease("v0.1.0", { body: "new notes", prerelease: true });
        const copy = mirrored(sourceRelease("v0.1.0"), 1);

        const [entry] = plan([release], [copy]).releases;

        expect(entry.update).toEqual({ name: "0.1.0", body: "new notes", prerelease: true });
        expect(entry.create).toBeNull();
        expect(entry.uploadAssets).toEqual([]);
        expect(entry.publish).toBe(false);
    });

    it("replaces a file whose size differs or whose upload never finished, and removes extra files", () => {
        const release = sourceRelease("v0.1.0", {
            assets: [
                { name: "same.dmg", size: 100, url: "u1" },
                { name: "resized.exe", size: 200, url: "u2" },
                { name: "broken.sha256", size: 90, url: "u3" },
                { name: "missing.sha256", size: 92, url: "u4" }
            ]
        });
        const copy = mirrored(release, 1, {
            assets: [
                { id: 11, name: "same.dmg", size: 100, complete: true },
                { id: 12, name: "resized.exe", size: 150, complete: true },
                { id: 13, name: "broken.sha256", size: 90, complete: false },
                { id: 14, name: "extra.zip", size: 5, complete: true }
            ]
        });

        const [entry] = plan([release], [copy]).releases;

        expect(entry.removeAssets.map((asset) => asset.name)).toEqual(["resized.exe", "broken.sha256", "extra.zip"]);
        expect(entry.uploadAssets.map((asset) => asset.name)).toEqual(["resized.exe", "broken.sha256", "missing.sha256"]);
        expect(entry.update).toBeNull();
    });

    it("finishes a release an earlier run left as a draft", () => {
        const release = sourceRelease("v0.1.0");
        const copy = mirrored(release, 1, { draft: true, assets: [] });

        const [entry] = plan([release], [copy]).releases;

        expect(entry.publish).toBe(true);
        expect(entry.uploadAssets).toEqual(release.assets);
    });

    it("removes a release that is gone from the source", () => {
        const kept = sourceRelease("v0.2.0");
        const withdrawn = mirrored(sourceRelease("v0.1.9"), 7);

        const result = plan([kept], [mirrored(kept, 1), withdrawn]);

        expect(result.removeReleases).toEqual([withdrawn]);
        expect(result.releases).toEqual([]);
    });

    it("leaves a release that was just published alone, without removing its copy", () => {
        const fresh = sourceRelease("v0.3.0", { createdAt: NOW - 60_000 });
        const settled = sourceRelease("v0.2.0");

        const result = plan([fresh, settled], [mirrored(fresh, 3, { assets: [] })]);

        expect(result.waiting).toEqual(["v0.3.0"]);
        expect(result.releases.map((entry) => entry.tag)).toEqual(["v0.2.0"]);
        expect(result.removeReleases).toEqual([]);
    });
});

/** 호출을 차례로 적어 두는 가짜 원본과 미러. */
function fakes(sourceReleases, targetReleases, { tags = null } = {}) {
    const calls = [];
    const time = { now: NOW };
    let nextId = 100;

    const source = {
        list: async () => sourceReleases,
        download: async (asset) => {
            calls.push(`download ${asset.name}`);
            return { blob: `bytes of ${asset.name}`, dispose: async () => calls.push(`dispose ${asset.name}`) };
        }
    };

    const target = {
        list: async () => targetReleases,
        hasTag: async (tag) => tags === null || tags.includes(tag),
        create: async (tag, fields) => {
            calls.push(`create ${tag} "${fields.name}"`);
            nextId += 1;
            return { id: nextId, tag, ...fields, draft: true, uploadUrl: `https://uploads.example.org/${nextId}`, assets: [] };
        },
        update: async (release, fields) => calls.push(`update ${release.tag} "${fields.body}"`),
        publish: async (release, prerelease) => calls.push(`publish ${release.tag} prerelease=${prerelease}`),
        remove: async (release) => calls.push(`remove ${release.tag}`),
        removeAsset: async (asset) => calls.push(`remove file ${asset.name}`),
        upload: async (release, name, blob) => calls.push(`upload ${name} to ${release.id} (${blob})`)
    };

    const clock = {
        now: () => time.now,
        sleep: async (ms) => {
            calls.push(`sleep ${ms}`);
            time.now += ms;
        }
    };

    const log = { step: () => {}, info: () => {}, warn: () => {}, error: () => {} };

    return { source, target, clock, log, calls };
}

describe("mirrorReleases", () => {
    it("creates a draft, copies the files, then publishes", async () => {
        const release = sourceRelease("v0.1.0");
        const { calls, ...parts } = fakes([release], []);

        const summary = await mirrorReleases({ ...parts, settleMs: SETTLE });

        expect(calls).toEqual([
            "create v0.1.0 \"0.1.0\"",
            "download app_v0.1.0.dmg",
            "upload app_v0.1.0.dmg to 101 (bytes of app_v0.1.0.dmg)",
            "dispose app_v0.1.0.dmg",
            "publish v0.1.0 prerelease=false"
        ]);
        expect(summary).toMatchObject({ created: ["v0.1.0"], updated: [], removed: [], uploaded: 1, skipped: [], waiting: [] });
    });

    it("leaves a release whose tag has not reached the mirror for the next run", async () => {
        const { calls, ...parts } = fakes([sourceRelease("v0.1.0"), sourceRelease("v0.2.0")], [], { tags: ["v0.2.0"] });

        const summary = await mirrorReleases({ ...parts, settleMs: SETTLE });

        expect(calls.filter((call) => call.startsWith("create"))).toEqual(["create v0.2.0 \"0.2.0\""]);
        expect(summary.created).toEqual(["v0.2.0"]);
        expect(summary.skipped).toEqual(["v0.1.0"]);
    });

    it("updates, swaps files and removes withdrawn releases on an existing mirror", async () => {
        const release = sourceRelease("v0.2.0", { body: "fixed notes" });
        const copy = mirrored(sourceRelease("v0.2.0"), 2, { assets: [{ id: 21, name: "old.dmg", size: 1, complete: true }] });
        const withdrawn = mirrored(sourceRelease("v0.1.9"), 1);
        const { calls, ...parts } = fakes([release], [copy, withdrawn]);

        const summary = await mirrorReleases({ ...parts, settleMs: SETTLE });

        expect(calls).toEqual([
            "update v0.2.0 \"fixed notes\"",
            "remove file old.dmg",
            "download app_v0.2.0.dmg",
            "upload app_v0.2.0.dmg to 2 (bytes of app_v0.2.0.dmg)",
            "dispose app_v0.2.0.dmg",
            "remove v0.1.9"
        ]);
        expect(summary).toMatchObject({ created: [], updated: ["v0.2.0"], removed: ["v0.1.9"], uploaded: 1 });
    });

    it("waits for a release that was just published and then mirrors it", async () => {
        const fresh = sourceRelease("v0.3.0", { createdAt: NOW - 100_000 });
        const { calls, ...parts } = fakes([fresh], []);

        const summary = await mirrorReleases({ ...parts, settleMs: SETTLE });

        expect(calls[0]).toBe("sleep 200000");
        expect(calls[1]).toBe("create v0.3.0 \"0.3.0\"");
        expect(summary.waiting).toEqual([]);
        expect(summary.created).toEqual(["v0.3.0"]);
    });

    it("refuses to empty the mirror when the source lists nothing", async () => {
        const { calls, ...parts } = fakes([], [mirrored(sourceRelease("v0.1.0"), 1)]);

        await expect(mirrorReleases({ ...parts, settleMs: SETTLE })).rejects.toThrow(/refusing to remove every release/);
        expect(calls).toEqual([]);
    });

    it("changes nothing in a dry run", async () => {
        const fresh = sourceRelease("v0.3.0", { createdAt: NOW - 100_000 });
        const withdrawn = mirrored(sourceRelease("v0.1.9"), 1);
        const { calls, ...parts } = fakes([sourceRelease("v0.2.0"), fresh], [withdrawn], { tags: [] });

        const summary = await mirrorReleases({ ...parts, settleMs: SETTLE, dryRun: true });

        expect(calls).toEqual([]);
        expect(summary).toMatchObject({ created: ["v0.2.0"], removed: ["v0.1.9"], uploaded: 1, waiting: ["v0.3.0"] });
    });
});
