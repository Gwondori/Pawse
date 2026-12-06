// @vitest-environment node
import { createServer } from "node:http";

import { afterEach, beforeEach, describe, expect, it } from "vitest";

import { createSource, createTarget } from "./mirror-clients.mjs";
import { mirrorReleases } from "./mirror.mjs";
import { parseRemote } from "./remote.mjs";

const SOURCE_PATH = "/api/v1/repos/Owner/app";
const TARGET_PATH = "/gh/repos/someone/app";
const TOKEN = "test-token";
const NOW = Date.parse("2026-01-10T00:00:00Z");
const SETTLE = 300_000;

/**
 * 이 컴퓨터에 띄우는 가짜 서버 하나가 원본(Gitea)과 미러(GitHub)의 API를 둘 다 흉내 낸다.
 * 실제 서버가 주는 필드 가운데 클라이언트가 읽는 것만 둔다.
 */
function startServer(state) {
    const server = createServer((request, response) => {
        const chunks = [];

        request.on("data", (chunk) => chunks.push(chunk));
        request.on("end", () => {
            const url = new URL(request.url, "http://localhost");
            const body = Buffer.concat(chunks);

            state.requests.push({ method: request.method, path: url.pathname, authorization: request.headers.authorization ?? null });

            try {
                handle(state, request, url, body, response);
            } catch (error) {
                response.writeHead(500).end(String(error));
            }
        });
    });

    return new Promise((resolve) => {
        server.listen(0, "127.0.0.1", () => resolve(server));
    });
}

function json(response, status, value) {
    response.writeHead(status, { "Content-Type": "application/json" }).end(value === undefined ? "" : JSON.stringify(value));
}

function page(items, url, sizeName) {
    const size = Math.min(Number(url.searchParams.get(sizeName)), 2);
    const start = (Number(url.searchParams.get("page")) - 1) * size;
    return items.slice(start, start + size);
}

function handle(state, request, url, body, response) {
    const { method } = request;
    const path = url.pathname;
    const origin = `http://${request.headers.host}`;

    if (method === "GET" && path === `${SOURCE_PATH}/releases`) {
        // 한 쪽에 두 개씩만 준다. 클라이언트가 쪽을 넘기는지 본다.
        return json(response, state.sourceStatus, page(state.source, url, "limit"));
    }

    if (method === "GET" && path.startsWith("/files/")) {
        const file = state.files[path.slice("/files/".length)];
        return file ? response.writeHead(200).end(file) : response.writeHead(404).end("no such file");
    }

    if (method === "GET" && path === `${TARGET_PATH}/releases`) {
        return json(response, 200, page(state.target, url, "per_page"));
    }

    if (method === "GET" && path.startsWith(`${TARGET_PATH}/git/ref/tags/`)) {
        const tag = decodeURIComponent(path.slice(`${TARGET_PATH}/git/ref/tags/`.length));
        return state.tags.includes(tag) ? json(response, 200, { ref: `refs/tags/${tag}` }) : json(response, 404, { message: "Not Found" });
    }

    if (method === "POST" && path === `${TARGET_PATH}/releases`) {
        const fields = JSON.parse(body.toString("utf8"));
        const id = state.nextId += 1;
        const release = { id, ...fields, upload_url: `${origin}/uploads/${id}/assets{?name,label}`, assets: [] };
        state.target.push(release);
        return json(response, 201, release);
    }

    const releaseMatch = new RegExp(`^${TARGET_PATH}/releases/(\\d+)$`).exec(path);

    if (releaseMatch) {
        const index = state.target.findIndex((release) => release.id === Number(releaseMatch[1]));

        if (method === "PATCH") {
            Object.assign(state.target[index], JSON.parse(body.toString("utf8")));
            return json(response, 200, state.target[index]);
        }

        if (method === "DELETE") {
            state.target.splice(index, 1);
            return response.writeHead(204).end();
        }
    }

    const assetMatch = new RegExp(`^${TARGET_PATH}/releases/assets/(\\d+)$`).exec(path);

    if (assetMatch && method === "DELETE") {
        for (const release of state.target) {
            release.assets = release.assets.filter((asset) => asset.id !== Number(assetMatch[1]));
        }

        return response.writeHead(204).end();
    }

    const uploadMatch = /^\/uploads\/(\d+)\/assets$/.exec(path);

    if (uploadMatch && method === "POST") {
        const release = state.target.find((candidate) => candidate.id === Number(uploadMatch[1]));
        const name = url.searchParams.get("name");

        // 같은 이름이 이미 있으면 실제 서버처럼 거절한다.
        if (release.assets.some((asset) => asset.name === name)) {
            return json(response, 422, { message: "already_exists" });
        }

        const asset = { id: state.nextId += 1, name, size: body.length, state: "uploaded", content: body.toString("utf8"), type: request.headers["content-type"] };
        release.assets.push(asset);
        return json(response, 201, asset);
    }

    return json(response, 404, { message: `no route for ${method} ${path}` });
}

function sourceRelease(origin, tag, createdAt, files) {
    return {
        tag_name: tag,
        name: tag.slice(1),
        body: `notes for ${tag}\r\n`,
        draft: false,
        prerelease: false,
        created_at: createdAt,
        assets: Object.entries(files).map(([name, content]) => ({ name, size: Buffer.byteLength(content), browser_download_url: `${origin}/files/${name}` }))
    };
}

describe("mirror clients against a local server", () => {
    let server;
    let origin;
    let state;
    let parts;

    beforeEach(async () => {
        state = { source: [], target: [], tags: [], files: {}, requests: [], nextId: 100, sourceStatus: 200 };
        server = await startServer(state);
        origin = `http://127.0.0.1:${server.address().port}`;

        const logged = [];

        parts = {
            source: createSource(parseRemote(`${origin}/Owner/app`)),
            target: createTarget(`${origin}${TARGET_PATH}`, TOKEN),
            clock: { now: () => NOW, sleep: async () => {} },
            log: { step: (message) => logged.push(message), info: () => {}, warn: (message) => logged.push(message), error: () => {} },
            settleMs: SETTLE
        };
    });

    afterEach(async () => {
        await new Promise((resolve) => {
            server.close(resolve);
        });
    });

    function publish(tag, createdAt, files) {
        Object.assign(state.files, files);
        state.source.push(sourceRelease(origin, tag, createdAt, files));
        state.tags.push(tag);
    }

    it("copies every release with its files and publishes them, oldest first", async () => {
        publish("v0.3.0", "2026-01-03T00:00:00Z", { "app_0.3.0.dmg": "third installer", "app_0.3.0.dmg.sha256": "cc" });
        publish("v0.1.0", "2026-01-01T00:00:00Z", { "app_0.1.0.dmg": "first installer" });
        publish("v0.2.0", "2026-01-02T00:00:00Z", { "app_0.2.0.dmg": "second installer" });

        const summary = await mirrorReleases(parts);

        expect(summary).toMatchObject({ created: ["v0.1.0", "v0.2.0", "v0.3.0"], uploaded: 4, skipped: [] });
        expect(state.target.map((release) => release.tag_name)).toEqual(["v0.1.0", "v0.2.0", "v0.3.0"]);

        const newest = state.target[2];

        expect(newest).toMatchObject({ name: "0.3.0", body: "notes for v0.3.0", draft: false, prerelease: false, make_latest: "legacy" });
        expect(newest.assets.map((asset) => [asset.name, asset.content, asset.type])).toEqual([
            ["app_0.3.0.dmg", "third installer", "application/octet-stream"],
            ["app_0.3.0.dmg.sha256", "cc", "application/octet-stream"]
        ]);

        // 미러에는 토큰을 보내고, 원본에는 보내지 않는다.
        expect(state.requests.filter((request) => request.path.startsWith("/gh/") || request.path.startsWith("/uploads/")).every((request) => request.authorization === `Bearer ${TOKEN}`)).toBe(true);
        expect(state.requests.filter((request) => request.path.startsWith("/api/") || request.path.startsWith("/files/")).every((request) => request.authorization === null)).toBe(true);
    });

    it("does nothing on a second run", async () => {
        publish("v0.1.0", "2026-01-01T00:00:00Z", { "app_0.1.0.dmg": "first installer" });
        publish("v0.2.0", "2026-01-02T00:00:00Z", { "app_0.2.0.dmg": "second installer" });
        publish("v0.3.0", "2026-01-03T00:00:00Z", { "app_0.3.0.dmg": "third installer" });
        await mirrorReleases(parts);
        state.requests.length = 0;

        const summary = await mirrorReleases(parts);

        expect(summary).toMatchObject({ created: [], updated: [], removed: [], uploaded: 0 });
        expect(state.requests.every((request) => request.method === "GET")).toBe(true);
    });

    it("follows a release that was edited, re-uploaded or withdrawn at the source", async () => {
        publish("v0.1.0", "2026-01-01T00:00:00Z", { "app_0.1.0.dmg": "first installer" });
        publish("v0.2.0", "2026-01-02T00:00:00Z", { "app_0.2.0.dmg": "second installer" });
        await mirrorReleases(parts);

        // v0.1.0을 내리고, v0.2.0의 본문과 설치 파일을 바꾼다.
        state.source = state.source.filter((release) => release.tag_name !== "v0.1.0");
        state.files["app_0.2.0.dmg"] = "second installer, rebuilt";
        state.source[0].body = "corrected notes";
        state.source[0].assets[0].size = Buffer.byteLength(state.files["app_0.2.0.dmg"]);

        const summary = await mirrorReleases(parts);

        expect(summary).toMatchObject({ created: [], updated: ["v0.2.0"], removed: ["v0.1.0"], uploaded: 1 });
        expect(state.target).toHaveLength(1);
        expect(state.target[0]).toMatchObject({ tag_name: "v0.2.0", body: "corrected notes" });
        expect(state.target[0].assets.map((asset) => asset.content)).toEqual(["second installer, rebuilt"]);
    });

    it("waits for the tag before creating a release", async () => {
        publish("v0.1.0", "2026-01-01T00:00:00Z", { "app_0.1.0.dmg": "first installer" });
        state.tags = [];

        const summary = await mirrorReleases(parts);

        expect(summary.skipped).toEqual(["v0.1.0"]);
        expect(state.target).toEqual([]);
    });

    it("stops when a file comes down with a different size than listed", async () => {
        publish("v0.1.0", "2026-01-01T00:00:00Z", { "app_0.1.0.dmg": "first installer" });
        state.files["app_0.1.0.dmg"] = "cut off";

        await expect(mirrorReleases(parts)).rejects.toThrow(/came down as 7 bytes, the source lists 15/);
        // 초안으로 남아 공개되지 않는다. 다음 실행이 마저 채운다.
        expect(state.target[0]).toMatchObject({ tag_name: "v0.1.0", draft: true, assets: [] });
    });

    it("stops without touching the mirror when the source cannot be read", async () => {
        publish("v0.1.0", "2026-01-01T00:00:00Z", { "app_0.1.0.dmg": "first installer" });
        await mirrorReleases(parts);
        state.sourceStatus = 502;

        await expect(mirrorReleases(parts)).rejects.toThrow(/listing the source releases failed \(HTTP 502\)/);
        expect(state.target).toHaveLength(1);
    });
});
