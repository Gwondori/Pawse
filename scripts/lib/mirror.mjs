/**
 * 원본 저장소의 릴리스를 미러 저장소에 그대로 옮긴다.
 *
 * 여기에는 무엇을 바꿔야 하는지 정하는 계산(planMirror)과 그 순서대로 실행하는 흐름(mirrorReleases)만 둔다.
 * 두 서버와 실제로 통신하는 부분은 mirror-releases.mjs가 만들어 넘긴다.
 *
 * 릴리스 모양
 *   원본: { tag, name, body, prerelease, createdAt(ms), assets: [{ name, size, url }] }
 *   미러: { id, tag, name, body, prerelease, draft, uploadUrl, assets: [{ id, name, size, complete }] }
 */

/** 같은 본문도 서버마다 줄 끝과 앞뒤 공백이 다르게 돌아온다. 비교하고 보낼 때는 이 모양으로 맞춘다. */
export function normalizeBody(body) {
    return (body ?? "").replace(/\r\n/g, "\n").trim();
}

function sameAsset(sourceAsset, targetAsset) {
    return targetAsset.complete && targetAsset.name === sourceAsset.name && targetAsset.size === sourceAsset.size;
}

/**
 * 미러를 원본과 같게 만들려면 할 일을 정한다.
 *
 * 만든 지 settleMs가 지나지 않은 원본 릴리스는 건드리지 않고 waiting에 적는다.
 * 릴리스를 만든 직후에는 첨부 파일이 아직 올라가는 중일 수 있다.
 */
export function planMirror(source, target, { now, settleMs }) {
    const targetByTag = new Map(target.map((release) => [release.tag, release]));
    const sourceTags = new Set(source.map((release) => release.tag));
    const waiting = [];
    const releases = [];

    // 오래된 것부터 옮긴다. 가장 새 릴리스가 마지막에 공개되어야 미러에서도 최신으로 보인다.
    for (const release of [...source].sort((a, b) => a.createdAt - b.createdAt)) {
        if (now - release.createdAt < settleMs) {
            waiting.push(release.tag);
            continue;
        }

        const wanted = { name: release.name, body: normalizeBody(release.body), prerelease: release.prerelease };
        const existing = targetByTag.get(release.tag);

        if (!existing) {
            releases.push({ tag: release.tag, existing: null, create: wanted, update: null, removeAssets: [], uploadAssets: release.assets, publish: true });
            continue;
        }

        const changed = existing.name !== wanted.name
            || normalizeBody(existing.body) !== wanted.body
            || existing.prerelease !== wanted.prerelease;
        const removeAssets = existing.assets.filter((asset) => !release.assets.some((wantedAsset) => sameAsset(wantedAsset, asset)));
        const uploadAssets = release.assets.filter((asset) => !existing.assets.some((present) => sameAsset(asset, present)));

        if (changed || removeAssets.length > 0 || uploadAssets.length > 0 || existing.draft) {
            releases.push({
                tag: release.tag,
                existing,
                create: null,
                update: changed ? wanted : null,
                removeAssets,
                uploadAssets,
                // 초안으로 남아 있으면 지난 실행이 도중에 멈춘 것이다. 마저 채우고 공개한다.
                publish: existing.draft
            });
        }
    }

    const removeReleases = target.filter((release) => !sourceTags.has(release.tag));

    return { waiting, releases, removeReleases };
}

/** waiting에 든 릴리스가 모두 settleMs를 넘길 때까지 남은 시간(ms). */
function remainingSettle(source, waiting, now, settleMs) {
    const newest = Math.max(...source.filter((release) => waiting.includes(release.tag)).map((release) => release.createdAt));
    return Math.max(0, newest + settleMs - now);
}

/**
 * 원본의 릴리스를 미러에 옮긴다.
 *
 * source: { list(), download(asset) -> { blob, dispose() } }
 * target: { list(), hasTag(tag), create(tag, fields) -> 미러 릴리스, update(release, fields), publish(release, prerelease),
 *           remove(release), removeAsset(asset), upload(release, name, blob) }
 * clock:  { now(), sleep(ms) }
 *
 * dryRun이면 할 일만 알리고 아무것도 바꾸지 않는다.
 */
export async function mirrorReleases({ source, target, clock, log, settleMs, dryRun = false }) {
    let sourceReleases = await source.list();
    const targetReleases = await target.list();

    // 원본 목록이 비어 돌아오면(서버 문제일 수 있다) 미러의 릴리스를 모두 지우게 된다. 그 경우는 멈춘다.
    if (sourceReleases.length === 0 && targetReleases.length > 0) {
        throw new Error("the source lists no releases; refusing to remove every release from the mirror");
    }

    let plan = planMirror(sourceReleases, targetReleases, { now: clock.now(), settleMs });

    if (plan.waiting.length > 0 && !dryRun) {
        const wait = remainingSettle(sourceReleases, plan.waiting, clock.now(), settleMs);
        log.info(`${plan.waiting.join(", ")} was just published; waiting ${Math.ceil(wait / 1000)}s for its files to finish uploading`);
        await clock.sleep(wait);
        sourceReleases = await source.list();
        plan = planMirror(sourceReleases, targetReleases, { now: clock.now(), settleMs });
    }

    const summary = { created: [], updated: [], removed: [], uploaded: 0, skipped: [], waiting: plan.waiting };

    for (const entry of plan.releases) {
        let release = entry.existing;

        if (entry.create) {
            // 태그가 미러에 없는데 릴리스를 만들면 미러 서버가 기본 브랜치 끝에 태그를 새로 만든다. 태그가 올 때까지 미룬다.
            if (!dryRun && !(await target.hasTag(entry.tag))) {
                log.warn(`${entry.tag}: the tag is not on the mirror yet; leaving the release for the next run`);
                summary.skipped.push(entry.tag);
                continue;
            }

            log.step(`${entry.tag}: creating the release (${entry.uploadAssets.length} files)`);
            summary.created.push(entry.tag);

            if (!dryRun) {
                // 초안으로 만들어 파일을 다 올린 뒤 공개한다. 파일이 빠진 릴리스가 보이는 시간을 없앤다.
                release = await target.create(entry.tag, entry.create);
            }
        } else {
            summary.updated.push(entry.tag);
        }

        if (entry.update) {
            log.step(`${entry.tag}: updating the title and notes`);

            if (!dryRun) {
                await target.update(release, entry.update);
            }
        }

        for (const asset of entry.removeAssets) {
            log.step(`${entry.tag}: removing ${asset.name}`);

            if (!dryRun) {
                await target.removeAsset(asset);
            }
        }

        for (const asset of entry.uploadAssets) {
            log.step(`${entry.tag}: copying ${asset.name} (${asset.size} bytes)`);
            summary.uploaded += 1;

            if (!dryRun) {
                const file = await source.download(asset);

                try {
                    await target.upload(release, asset.name, file.blob);
                } finally {
                    await file.dispose();
                }
            }
        }

        if (entry.publish) {
            log.step(`${entry.tag}: publishing`);

            if (!dryRun) {
                await target.publish(release, (entry.create ?? entry.update ?? entry.existing).prerelease);
            }
        }
    }

    for (const release of plan.removeReleases) {
        log.step(`${release.tag}: removing the release (it is gone from the source)`);
        summary.removed.push(release.tag);

        if (!dryRun) {
            await target.remove(release);
        }
    }

    return summary;
}
