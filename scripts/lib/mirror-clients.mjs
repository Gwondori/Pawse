/**
 * 릴리스 미러가 두 서버와 통신하는 부분. 원본은 Gitea, 미러는 GitHub이다.
 * 무엇을 옮길지는 mirror.mjs가 정하고, 여기는 그 일을 API 호출로 옮기기만 한다.
 */

import { createWriteStream, openAsBlob } from "node:fs";
import { mkdtemp, rm, stat } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";

import { apiBase } from "./remote.mjs";

const SOURCE_PAGE_SIZE = 50;
const TARGET_PAGE_SIZE = 100;
// 요청에 붙이는 클라이언트 이름. 저장소나 사용자 정보는 넣지 않는다.
const USER_AGENT = "release-mirror";

async function fail(response, what) {
    const body = await response.text();
    throw new Error(`${what} failed (HTTP ${response.status}): ${body.slice(0, 300)}`);
}

/** 빈 쪽이 올 때까지 쪽을 넘기며 모은다. 서버가 쪽 크기를 더 작게 잡아도 빠뜨리지 않는다. */
async function listAll(fetchPage, what) {
    const items = [];

    for (let page = 1; ; page += 1) {
        const response = await fetchPage(page);

        if (!response.ok) {
            await fail(response, what);
        }

        const batch = await response.json();

        if (batch.length === 0) {
            return items;
        }

        items.push(...batch);
    }
}

/** 원본(Gitea). 공개 저장소를 로그인 없이 읽는다. */
export function createSource(remote) {
    const base = apiBase(remote);
    const headers = { Accept: "application/json", "User-Agent": USER_AGENT };

    return {
        async list() {
            const releases = await listAll(
                (page) => fetch(`${base}/releases?limit=${SOURCE_PAGE_SIZE}&page=${page}`, { headers }),
                "listing the source releases"
            );

            return releases.filter((release) => !release.draft).map((release) => ({
                tag: release.tag_name,
                name: release.name,
                body: release.body,
                prerelease: release.prerelease,
                createdAt: Date.parse(release.created_at),
                assets: (release.assets ?? []).map((asset) => ({ name: asset.name, size: asset.size, url: asset.browser_download_url }))
            }));
        },

        /** 첨부 파일을 임시 폴더에 내려받는다. 크기가 목록과 다르면 멈춘다. */
        async download(asset) {
            const directory = await mkdtemp(join(tmpdir(), "release-mirror-"));
            const path = join(directory, "asset");
            const dispose = () => rm(directory, { recursive: true, force: true });

            try {
                const response = await fetch(asset.url, { headers: { "User-Agent": USER_AGENT } });

                if (!response.ok) {
                    await fail(response, `downloading ${asset.name}`);
                }

                await pipeline(Readable.fromWeb(response.body), createWriteStream(path));

                const { size } = await stat(path);

                if (size !== asset.size) {
                    throw new Error(`${asset.name} came down as ${size} bytes, the source lists ${asset.size}`);
                }

                return { blob: await openAsBlob(path), dispose };
            } catch (error) {
                await dispose();
                throw error;
            }
        }
    };
}

/** 미러(GitHub). */
export function createTarget(base, token) {
    const request = (url, init = {}) => {
        // 올리는 주소는 서버가 준 완전한 주소이고, 나머지는 저장소 API 주소 뒤에 붙이는 경로다.
        return fetch(URL.canParse(url) ? url : `${base}${url}`, {
            ...init,
            headers: {
                Accept: "application/vnd.github+json",
                "User-Agent": USER_AGENT,
                ...(token ? { Authorization: `Bearer ${token}` } : {}),
                ...(init.headers ?? {})
            }
        });
    };

    const send = async (url, method, body, what) => {
        const response = await request(url, {
            method,
            headers: body === undefined ? {} : { "Content-Type": "application/json" },
            body: body === undefined ? undefined : JSON.stringify(body)
        });

        if (!response.ok) {
            await fail(response, what);
        }

        return response.status === 204 ? null : response.json();
    };

    const toRelease = (release) => ({
        id: release.id,
        tag: release.tag_name,
        name: release.name ?? "",
        body: release.body ?? "",
        prerelease: release.prerelease,
        draft: release.draft,
        // 주소 끝의 {?name,label}은 URI 템플릿이다. 떼고 쓴다.
        uploadUrl: release.upload_url.replace(/\{[^}]*\}$/, ""),
        // 올리다 끊긴 파일은 state가 uploaded가 아니다. 지우고 다시 올린다.
        assets: (release.assets ?? []).map((asset) => ({ id: asset.id, name: asset.name, size: asset.size, complete: asset.state === "uploaded" }))
    });

    return {
        async list() {
            const releases = await listAll(
                (page) => request(`/releases?per_page=${TARGET_PAGE_SIZE}&page=${page}`),
                "listing the mirror releases"
            );

            return releases.map(toRelease);
        },

        async hasTag(tag) {
            const response = await request(`/git/ref/tags/${tag.split("/").map(encodeURIComponent).join("/")}`);

            if (response.status === 404) {
                return false;
            }

            if (!response.ok) {
                await fail(response, `looking up the tag ${tag}`);
            }

            return true;
        },

        async create(tag, fields) {
            return toRelease(await send("/releases", "POST", { tag_name: tag, ...fields, draft: true }, `creating the release ${tag}`));
        },

        async update(release, fields) {
            await send(`/releases/${release.id}`, "PATCH", fields, `updating the release ${release.tag}`);
        },

        /** 초안을 공개한다. 최신 표시는 미러 서버가 날짜와 버전으로 정하게 둔다(옮긴 순서에 따라 바뀌지 않게). */
        async publish(release, prerelease) {
            const body = { draft: false, make_latest: prerelease ? "false" : "legacy" };
            await send(`/releases/${release.id}`, "PATCH", body, `publishing the release ${release.tag}`);
        },

        async remove(release) {
            await send(`/releases/${release.id}`, "DELETE", undefined, `removing the release ${release.tag}`);
        },

        async removeAsset(asset) {
            await send(`/releases/assets/${asset.id}`, "DELETE", undefined, `removing ${asset.name}`);
        },

        async upload(release, name, blob) {
            const response = await request(`${release.uploadUrl}?name=${encodeURIComponent(name)}`, {
                method: "POST",
                headers: { "Content-Type": "application/octet-stream" },
                body: blob
            });

            if (!response.ok) {
                await fail(response, `uploading ${name}`);
            }
        }
    };
}
