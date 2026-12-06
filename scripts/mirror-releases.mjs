#!/usr/bin/env node
/**
 * Gitea 저장소의 릴리스(제목, 본문, 첨부 파일)를 GitHub 저장소의 릴리스로 그대로 옮긴다.
 *
 * 코드와 태그는 Gitea의 푸시 미러가 옮긴다. 푸시 미러는 릴리스를 옮기지 않으므로 이 스크립트가 맡는다.
 * GitHub Actions(.github/workflows/mirror-releases.yml)에서 돌리도록 만들었고, 여러 번 돌려도 결과가 같다.
 *   - 원본에 있고 미러에 없는 릴리스는 만든다(오래된 것부터, 파일을 다 올린 뒤 공개).
 *   - 제목, 본문, 첨부 파일이 달라졌으면 맞춘다.
 *   - 원본에서 지운 릴리스는 미러에서도 지운다. 태그는 푸시 미러가 맡으므로 건드리지 않는다.
 *
 * 사용법:
 *   MIRROR_SOURCE=https://git.example.org/Owner/repo GITHUB_REPOSITORY=owner/repo GITHUB_TOKEN=... \
 *       node scripts/mirror-releases.mjs [--dry-run]
 *
 * 환경 변수:
 *   MIRROR_SOURCE          원본 Gitea 저장소 주소(공개 저장소. 로그인 없이 읽는다)
 *   GITHUB_REPOSITORY      미러 저장소(owner/repo). Actions가 넣어 준다
 *   GITHUB_API_URL         GitHub API 주소. Actions가 넣어 준다
 *   GITHUB_TOKEN           미러 저장소에 릴리스를 쓸 수 있는 토큰(contents: write)
 *   MIRROR_SETTLE_SECONDS  방금 만든 원본 릴리스를 옮기기 전에 기다리는 시간(기본 300초)
 *
 * --dry-run은 할 일만 알리고 아무것도 바꾸지 않는다. 토큰 없이도 돈다(공개 저장소일 때).
 */

import { setTimeout as sleep } from "node:timers/promises";

import { log, output } from "./lib/log.mjs";
import { createSource, createTarget } from "./lib/mirror-clients.mjs";
import { mirrorReleases } from "./lib/mirror.mjs";
import { parseRemote } from "./lib/remote.mjs";

const DEFAULT_SETTLE_SECONDS = 300;

async function main() {
    const environment = process.env;
    const dryRun = process.argv.slice(2).includes("--dry-run");
    const sourceUrl = required(environment, "MIRROR_SOURCE");
    const repository = required(environment, "GITHUB_REPOSITORY");
    const apiUrl = required(environment, "GITHUB_API_URL");
    const token = dryRun ? environment.GITHUB_TOKEN ?? null : required(environment, "GITHUB_TOKEN");
    const settleSeconds = readSeconds(environment.MIRROR_SETTLE_SECONDS, DEFAULT_SETTLE_SECONDS);

    log.info(`source ${sourceUrl}`);
    log.info(`mirror ${repository}${dryRun ? " (dry run)" : ""}`);

    const summary = await mirrorReleases({
        source: createSource(parseRemote(sourceUrl)),
        target: createTarget(`${apiUrl}/repos/${repository}`, token),
        clock: { now: () => Date.now(), sleep },
        log,
        settleMs: settleSeconds * 1000,
        dryRun
    });

    const parts = [
        `created ${summary.created.length}`,
        `updated ${summary.updated.length}`,
        `removed ${summary.removed.length}`,
        `files copied ${summary.uploaded}`
    ];

    if (summary.skipped.length > 0) {
        parts.push(`left for the next run (no tag yet) ${summary.skipped.join(", ")}`);
    }

    if (summary.waiting.length > 0) {
        parts.push(`left for the next run (just published) ${summary.waiting.join(", ")}`);
    }

    output(parts.join(" · "));
}

function required(environment, name) {
    const value = environment[name];

    if (typeof value !== "string" || value.trim().length === 0) {
        throw new Error(`${name} is not set`);
    }

    return value.trim();
}

function readSeconds(value, fallback) {
    if (value === undefined || value.trim().length === 0) {
        return fallback;
    }

    const seconds = Number(value);

    if (!Number.isFinite(seconds) || seconds < 0) {
        throw new Error(`MIRROR_SETTLE_SECONDS has to be a number of seconds, got ${value}`);
    }

    return seconds;
}

main().catch((error) => {
    log.error(error.message);
    process.exitCode = 1;
});
