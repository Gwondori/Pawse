#!/usr/bin/env node
/**
 * Builds the installers, and uploads them to a Gitea release when asked to.
 *
 * Desktop targets that the host cannot build natively go through a Linux
 * container:
 *   - Windows: cross-built with cargo-xwin, so the container runs on the host
 *              architecture and needs no emulation.
 *   - Linux:   an AppImage has to run on the architecture it targets, so an
 *              x86_64 container is used (emulated on Apple Silicon).
 * macOS, Android and iOS are built natively; their SDKs only exist on the host.
 *
 * Usage:
 *   node scripts/release.mjs [options]
 *   GITEA_TOKEN=... node scripts/release.mjs --upload [options]
 *
 * Options:
 *   --targets <list>    what to build (names or groups, comma separated,
 *                       default: what this host builds natively)
 *   --all               everything this host can build
 *   --upload            publish the artifacts to a Gitea release
 *   --no-build          publish artifacts that are already built
 *   --tag <name>        release tag (default: v + the tauri.conf.json version)
 *   --notes-file <path> file to use as the release body
 *   --docker-context <name>  docker context to use for container builds
 *                            (also settable through TAURI_RELEASE_DOCKER_CONTEXT)
 *   --notary-profile <name>  notarytool keychain profile for notarizing the macOS dmg
 *                            (also settable through TAURI_RELEASE_NOTARY_PROFILE)
 *
 * macOS 서명: 키체인에 "Developer ID Application" 인증서가 있으면 그것으로 서명하고,
 * 없으면 임시 서명을 쓴다. 고르는 규칙과 공증 준비는 lib/macos.mjs에 있다.
 * dmg는 빌드하지 않을 때(--no-build)도 모아 올리기 전에 서명을 검사하고, 깨졌으면 멈춘다.
 *   --rebuild-image     rebuild the container image
 *   --draft             mark the release as a draft
 *   --prerelease        mark the release as a prerelease
 *   --allow-dirty       continue with uncommitted changes
 *   --force             continue when the tag points at another commit
 */

import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, openAsBlob } from "node:fs";
import { copyFile, mkdir, readdir, readFile, stat, writeFile } from "node:fs/promises";
import { basename, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { buildInContainer, dockerAvailable, ensureImage, nativePlatform } from "./lib/docker.mjs";
import { log, output } from "./lib/log.mjs";
import {
    inspectDiskImage,
    listSigningIdentities,
    notarizeDiskImage,
    pickSigningIdentity,
    signDiskImage,
    systemXattrEnvironment,
    tauriSigningArgs,
    usesCertificate
} from "./lib/macos.mjs";
import { parseArguments } from "./lib/options.mjs";
import { parseRemote } from "./lib/remote.mjs";
import { BUNDLE_ROOT, resolveTargets, TARGETS, usesContainer } from "./lib/targets.mjs";

const PROJECT_ROOT = resolve(fileURLToPath(new URL("..", import.meta.url)));
const PACKAGE_PATH = join(PROJECT_ROOT, "package.json");
const CONFIG_PATH = join(PROJECT_ROOT, "src-tauri", "tauri.conf.json");

/**
 * Directory the artifacts are gathered into.
 * The frontend output directory (`dist`) is deliberately not used: `frontendDist`
 * points at it, so installers left there end up inside the next build's binary.
 */
const RELEASE_DIR = join(PROJECT_ROOT, "release");
const DOCKER_CONTEXT_DIR = join(PROJECT_ROOT, "docker");

/** Environment variables the token is read from. */
const TOKEN_VARS = ["GITEA_TOKEN", "GITEA_API_TOKEN"];

/**
 * Host variables that are forwarded into the container when set.
 * `CARGO_BUILD_JOBS=1` is the usual escape hatch when parallel builds are
 * unstable under emulation.
 */
const PASSTHROUGH_ENV = ["CARGO_BUILD_JOBS"];

async function main() {
    const options = parseArguments(process.argv.slice(2));
    const targets = resolveTargets(options);

    const projectName = await readProjectName();
    const { version, productName } = await readConfig();
    const tag = options.tag ?? `v${version}`;
    // git only matters for the upload, so a build-only run works in a plain
    // copy of the sources with no repository and no remote.
    const head = options.upload ? git(["rev-parse", "HEAD"]) : gitOrNull(["rev-parse", "HEAD"]);
    const remote = options.upload ? parseRemote(git(["remote", "get-url", "origin"])) : null;

    if (remote) {
        log.info(`repository ${remote.owner}/${remote.repo} (${remote.origin})`);
    }

    log.info(`version ${version} · tag ${tag}${head ? ` · commit ${head.slice(0, 8)}` : ""}`);
    log.info(`targets ${targets.join(", ")}`);

    // Which commit an installer was built from only matters once it is published.
    if (options.upload) {
        verifyWorkingTree(options);
        verifyPushed(options, head);
    }

    if (options.build) {
        // The frontend is built on the host when a container is involved. Its
        // output is architecture independent, and building it under emulation
        // is slow and fragile.
        if (targets.some((name) => usesContainer(TARGETS[name]))) {
            buildFrontend();
        }

        const macIdentity = targets.includes("macos") ? chooseMacIdentity() : null;
        const macTools = targets.includes("macos")
            ? await systemXattrEnvironment(process.env)
            : { environment: {}, cleanup: async () => {} };

        try {
            for (const name of targets) {
                const extra = name === "macos"
                    ? { args: tauriSigningArgs(macIdentity), environment: macTools.environment }
                    : undefined;
                buildTarget(name, options, projectName, extra);
            }
        } finally {
            await macTools.cleanup();
        }

        if (usesCertificate(macIdentity)) {
            await finishMacDiskImages(macIdentity, options, version);
        }
    } else {
        log.info("skipping the build (--no-build)");
    }

    const artifacts = [];

    for (const name of targets) {
        const found = await collectArtifacts(TARGETS[name], { version, productName });

        if (found.length === 0) {
            const places = TARGETS[name].artifacts.map((rule) => rule.dir).join(", ");
            throw new Error(`${name}: no artifact found in ${places}`);
        }

        for (const artifact of found) {
            log.info(`${name} · ${basename(artifact.path)} (${formatBytes(artifact.size)})`);

            // 서명이 깨진 dmg는 받은 맥에서 "손상됨"으로 보이므로 여기서 멈춘다.
            const macos = name === "macos" ? await checkMacDiskImage(artifact.path, options) : null;
            artifacts.push({ ...artifact, target: name, macos });
        }
    }

    log.info(`artifacts gathered in ${RELEASE_DIR}`);

    if (!options.upload) {
        log.info("built only — pass --upload to publish these to a release");
        artifacts.forEach((artifact) => output(artifact.path));
        return;
    }

    const client = createClient(remote, readToken());

    await verifyTagCommit(client, tag, head, options);
    const release = await ensureRelease(client, { tag, head, productName, version, artifacts, options });

    for (const artifact of artifacts) {
        await uploadAsset(client, release, artifact.path);
        await uploadAsset(client, release, artifact.checksumPath);
    }

    log.step("upload finished");
    output(`${remote.origin}/${remote.owner}/${remote.repo}/releases/tag/${encodeURIComponent(tag)}`);
}

/**
 * extra는 네이티브 빌드에만 쓴다. args는 tauri 인자 끝에 붙고(macOS 서명 인증서),
 * environment는 tauri 프로세스의 환경 변수에 더해진다(macOS 기본 xattr).
 */
function buildTarget(name, options, projectName, extra = { args: [], environment: {} }) {
    const target = TARGETS[name];

    if (!usesContainer(target)) {
        buildNative(name, target, extra);
        return;
    }

    const context = options.dockerContext;

    if (!dockerAvailable(context)) {
        throw new Error(
            `${name} needs a container but docker is not usable`
            + (context ? ` (context: ${context})` : "")
        );
    }

    const dockerPlatform = target.container.platform ?? nativePlatform();

    // The images carry different toolchains, so each one gets its own tag.
    const tag = `${projectName}-build:${name}-${dockerPlatform.split("/").at(-1)}`;

    ensureImage({
        tag,
        dockerPlatform,
        contextDir: DOCKER_CONTEXT_DIR,
        buildArgs: target.container.imageArgs,
        context,
        rebuild: options.rebuildImage
    });

    buildInContainer({
        tag,
        dockerPlatform,
        projectRoot: PROJECT_ROOT,
        volumePrefix: projectName,
        cacheKey: name,
        buildArgs: target.container.buildArgs,
        env: passthroughEnv(),
        context,
        bundleParent: target.container.bundleParent,
        bundleDir: target.container.bundleDir,
        outputParent: join(PROJECT_ROOT, BUNDLE_ROOT)
    });
}

/** Forwards only the variables that are actually set on the host. */
function passthroughEnv() {
    return Object.fromEntries(
        PASSTHROUGH_ENV
            .filter((name) => process.env[name] !== undefined)
            .map((name) => [name, process.env[name]])
    );
}

function buildFrontend() {
    log.step("building the frontend on the host (npm run build)");
    run("npm", ["run", "build"]);
}

function buildNative(name, target, extra) {
    // Throws with an actionable message when an SDK is missing.
    const environment = { ...(target.environment ? target.environment() : {}), ...extra.environment };

    // The mobile projects are generated, not committed. Create them on demand.
    if (target.project && !existsSync(join(PROJECT_ROOT, target.project.marker))) {
        log.step(`${name}: generating ${target.project.marker}`);
        runTauri(target.project.initArgs, environment);
    }

    log.step(`${name}: tauri ${target.buildArgs.join(" ")}`);
    runTauri([...target.buildArgs, ...extra.args], environment);
}

/** 고른 인증서를 알린다. null이면 tauri.conf.json의 임시 서명으로 빌드한다. */
function chooseMacIdentity() {
    const identity = pickSigningIdentity(process.env, listSigningIdentities());

    if (usesCertificate(identity)) {
        log.info(`macos: signing with ${identity}`);
    } else {
        log.warn(
            "macos: no Developer ID Application certificate in the keychain, so the app gets an "
            + "ad-hoc signature. macOS blocks its first launch until it is allowed in "
            + "System Settings > Privacy & Security"
        );
    }

    return identity;
}

/** Developer ID로 빌드한 dmg에 서명하고, 프로필이 있으면 공증을 받는다. */
async function finishMacDiskImages(identity, options, version) {
    const paths = (await Promise.all(
        TARGETS.macos.artifacts.map((rule) => bundleFiles(rule, version))
    )).flat();

    for (const path of paths) {
        log.step(`macos: signing ${basename(path)}`);
        signDiskImage(path, identity);

        if (!options.notaryProfile) {
            log.warn(
                `macos: ${basename(path)} is signed but not notarized, so macOS still blocks its first `
                + "launch. Pass --notary-profile (see lib/macos.mjs for setting one up)"
            );
            continue;
        }

        log.step(`macos: notarizing ${basename(path)} (this usually takes a few minutes)`);
        const id = notarizeDiskImage(path, options.notaryProfile);
        log.info(`macos: notarized and stapled (submission ${id})`);
    }
}

/** dmg 안 앱의 서명을 검사해 알린다. 깨졌으면 inspectDiskImage가 예외를 던진다. */
async function checkMacDiskImage(path, options) {
    const reports = await inspectDiskImage(path);

    for (const report of reports) {
        const kind = report.adhoc ? "ad-hoc signature" : report.authority ?? "unknown signer";
        const gate = report.accepted ? "opens without a warning" : "first launch must be allowed by the user";
        log.info(`macos · ${report.app}: ${kind}, ${report.stapled ? "notarized" : "not notarized"}, ${gate}`);

        if (!report.accepted && options.upload) {
            log.warn(
                `macos: ${report.app} is not notarized. The release notes should tell users to use `
                + "Open Anyway in System Settings > Privacy & Security"
            );
        }
    }

    return reports;
}

function runTauri(args, environment) {
    run("node", [join("scripts", "tauri.mjs"), ...args], environment);
}

function run(command, args, environment = {}) {
    const result = spawnSync(command, args, {
        cwd: PROJECT_ROOT,
        stdio: "inherit",
        env: { ...process.env, ...environment },
        // npm and npx are .cmd files on Windows, so they need a shell.
        shell: process.platform === "win32"
    });

    if (result.status !== 0) {
        throw new Error(`${command} ${args.join(" ")} failed (exit code ${result.status})`);
    }
}

async function readProjectName() {
    const pkg = JSON.parse(await readFile(PACKAGE_PATH, "utf8"));

    if (typeof pkg.name !== "string") {
        throw new Error(`${PACKAGE_PATH} has no name`);
    }

    // Used for image tags and volume names, which have to be lowercase.
    return pkg.name.toLowerCase();
}

async function readConfig() {
    const config = JSON.parse(await readFile(CONFIG_PATH, "utf8"));

    if (typeof config.version !== "string") {
        throw new Error(`${CONFIG_PATH} has no version`);
    }

    return { version: config.version, productName: config.productName ?? "app" };
}

function git(args) {
    const result = spawnSync("git", args, { cwd: PROJECT_ROOT, encoding: "utf8" });

    if (result.status !== 0) {
        throw new Error(`git ${args.join(" ")} failed: ${result.stderr.trim()}`);
    }

    return result.stdout.trim();
}

/** The same, but null instead of an error when git cannot answer. */
function gitOrNull(args) {
    const result = spawnSync("git", args, { cwd: PROJECT_ROOT, encoding: "utf8" });
    return result.status === 0 ? result.stdout.trim() : null;
}

/** With uncommitted changes there is no telling which code an installer holds. */
function verifyWorkingTree(options) {
    const dirty = git(["status", "--porcelain"]);

    if (dirty.length === 0) {
        return;
    }

    if (options.allowDirty) {
        log.warn("building with uncommitted changes");
        return;
    }

    throw new Error("there are uncommitted changes. Commit them or pass --allow-dirty");
}

/** The commit the tag will point at has to exist on the remote. */
function verifyPushed(options, head) {
    const upstream = spawnSync("git", ["rev-parse", "@{u}"], { cwd: PROJECT_ROOT, encoding: "utf8" });

    if (upstream.status !== 0) {
        log.warn("the current branch tracks no remote branch");
        return;
    }

    if (upstream.stdout.trim() === head) {
        return;
    }

    if (options.force) {
        log.warn("building a commit that differs from the remote");
        return;
    }

    throw new Error("this commit is not on the remote. Push it or pass --force");
}

/**
 * Gathers this version's artifacts into `release/` and writes a checksum next
 * to each one. Every platform drops its output somewhere else, so this is the
 * one place they can all be seen.
 */
async function collectArtifacts(target, { version, productName }) {
    const artifacts = [];

    for (const rule of target.artifacts) {
        const matched = await bundleFiles(rule, version);

        if (matched.length > 1 && rule.name) {
            throw new Error(
                `${join(PROJECT_ROOT, rule.dir)} holds ${matched.length} ${rule.extension} files, so the one to `
                + "publish is ambiguous. Remove the stale ones and build again"
            );
        }

        await mkdir(RELEASE_DIR, { recursive: true });

        for (const source of matched) {
            const name = basename(source);
            const published = rule.name
                ? rule.name.replace("{product}", productName).replace("{version}", version)
                : name;
            const path = join(RELEASE_DIR, published);

            await copyFile(source, path);

            const info = await stat(path);
            const digest = await sha256(path);
            const checksumPath = `${path}.sha256`;

            await writeFile(checksumPath, `${digest}  ${published}\n`, "utf8");
            artifacts.push({ path, checksumPath, size: info.size, digest });
        }
    }

    return artifacts;
}

/** 규칙에 맞는 빌드 결과 파일의 경로. 폴더가 없으면 빈 목록이다. */
async function bundleFiles(rule, version) {
    const directory = join(PROJECT_ROOT, rule.dir);
    let entries = [];

    try {
        entries = await readdir(directory);
    } catch {
        return [];
    }

    return entries
        .filter((name) => {
            const versionMatches = rule.requireVersion === false || name.includes(version);
            return name.endsWith(rule.extension) && versionMatches;
        })
        .map((name) => join(directory, name));
}

async function sha256(path) {
    const hash = createHash("sha256");
    hash.update(await readFile(path));
    return hash.digest("hex");
}

function readToken() {
    for (const name of TOKEN_VARS) {
        const value = process.env[name];

        if (typeof value === "string" && value.trim().length > 0) {
            return value.trim();
        }
    }

    throw new Error(`${TOKEN_VARS[0]} needs a Gitea token (scope: write:repository)`);
}

function createClient(remote, token) {
    const base = `${remote.origin}/api/v1/repos`
        + `/${encodeURIComponent(remote.owner)}/${encodeURIComponent(remote.repo)}`;

    const request = (path, init = {}) => {
        return fetch(`${base}${path}`, {
            ...init,
            headers: {
                Authorization: `token ${token}`,
                Accept: "application/json",
                ...(init.headers ?? {})
            }
        });
    };

    return { base, request };
}

async function readJson(response) {
    const text = await response.text();
    return text.length === 0 ? null : JSON.parse(text);
}

async function fail(response, what) {
    const body = await response.text();
    throw new Error(`${what} failed (HTTP ${response.status}): ${body.slice(0, 300)}`);
}

/** A tag that already points elsewhere would mean installers built from different code. */
async function verifyTagCommit(client, tag, head, options) {
    const response = await client.request(`/tags/${encodeURIComponent(tag)}`);

    if (response.status === 404) {
        log.info(`tag ${tag} will be created at ${head.slice(0, 8)} with the release`);
        return;
    }

    if (!response.ok) {
        await fail(response, "looking up the tag");
    }

    const remoteTag = await readJson(response);
    const sha = remoteTag?.commit?.sha;

    if (sha === head) {
        log.info(`tag ${tag} points at the current commit`);
        return;
    }

    if (options.force) {
        log.warn(`tag ${tag} points at ${String(sha).slice(0, 8)} but HEAD is ${head.slice(0, 8)}`);
        return;
    }

    throw new Error(
        `tag ${tag} points at another commit (${String(sha).slice(0, 8)}). `
        + "Build from that commit or pass --force"
    );
}

/** Creates the release when it is missing and reuses it otherwise. The body is never overwritten. */
async function ensureRelease(client, { tag, head, productName, version, artifacts, options }) {
    const existing = await client.request(`/releases/tags/${encodeURIComponent(tag)}`);

    if (existing.ok) {
        const release = await readJson(existing);
        log.info(`adding to the existing release (id ${release.id})`);
        return release;
    }

    if (existing.status !== 404) {
        await fail(existing, "looking up the release");
    }

    const body = options.notesFile
        ? await readFile(resolve(options.notesFile), "utf8")
        : defaultNotes(productName, version, artifacts);

    log.step(`creating release ${tag}`);

    const created = await client.request("/releases", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
            tag_name: tag,
            target_commitish: head,
            name: version,
            body,
            draft: options.draft,
            prerelease: options.prerelease
        })
    });

    if (!created.ok) {
        await fail(created, "creating the release");
    }

    return readJson(created);
}

/** Replaces an asset of the same name, so the script can be run again safely. */
async function uploadAsset(client, release, path) {
    const name = basename(path);
    const duplicate = (release.assets ?? []).find((asset) => asset.name === name);

    if (duplicate) {
        log.info(`removing the existing asset ${name}`);
        const removed = await client.request(`/releases/${release.id}/assets/${duplicate.id}`, {
            method: "DELETE"
        });

        if (!removed.ok && removed.status !== 404) {
            await fail(removed, `removing ${name}`);
        }
    }

    log.step(`uploading ${name}`);

    const form = new FormData();
    form.append("attachment", await openAsBlob(path), name);

    const uploaded = await client.request(
        `/releases/${release.id}/assets?name=${encodeURIComponent(name)}`,
        { method: "POST", body: form }
    );

    if (!uploaded.ok) {
        await fail(uploaded, `uploading ${name}`);
    }
}

/** Lists what was actually built rather than a fixed platform table. */
function defaultNotes(productName, version, artifacts) {
    const rows = artifacts.map((artifact) => {
        return `| ${TARGETS[artifact.target].label} | \`${basename(artifact.path)}\` |`;
    });

    return [
        `${productName} ${version}`,
        "",
        "| Platform | File |",
        "|----------|------|",
        ...rows,
        "",
        "Each file ships with a `.sha256` next to it.",
        "",
        ...macSigningNote(artifacts),
        "The Windows, Linux, Android and iOS builds are not code signed. The mobile ones are meant for sideloading."
    ].join("\n");
}

/** 기본 릴리스 본문의 macOS 안내. 검사 결과에 맞춰 고른다. */
function macSigningNote(artifacts) {
    const reports = artifacts.flatMap((artifact) => artifact.macos ?? []);

    if (reports.length === 0) {
        return [];
    }

    if (reports.every((report) => report.accepted)) {
        return ["The macOS app is signed and notarized by Apple."];
    }

    // macOS 15부터는 Finder의 오른쪽 클릭 > 열기로 넘어갈 수 없다.
    return [
        "The macOS app is not notarized by Apple, so macOS blocks its first launch.",
        "Open System Settings > Privacy & Security and click Open Anyway."
    ];
}

function formatBytes(bytes) {
    const units = ["B", "KB", "MB", "GB"];
    let size = bytes;
    let unit = 0;

    while (size >= 1024 && unit < units.length - 1) {
        size /= 1024;
        unit += 1;
    }

    return `${size.toFixed(unit === 0 ? 0 : 1)} ${units[unit]}`;
}

main().catch((cause) => {
    log.error(cause instanceof Error ? cause.message : String(cause));
    process.exitCode = 1;
});
