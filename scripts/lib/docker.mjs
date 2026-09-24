/**
 * Runs a build inside a Linux container.
 *
 * colima usually does not share anything outside the home directory with its
 * VM, so bind mounts are avoided. The source is streamed in as a tar on stdin
 * and the artifacts come back as a tar on stdout instead. Caches live in named
 * volumes so rebuilds stay fast.
 */

import { spawnSync } from "node:child_process";
import { closeSync, mkdirSync, mkdtempSync, openSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { log } from "./log.mjs";

/**
 * Anything the container produces on its own is not sent over.
 * `dist` is the exception: the frontend bundle is architecture independent, so
 * the one built on the host is reused. `src-tauri/gen` only holds generated
 * schemas and the mobile projects, neither of which a desktop build needs.
 */
const EXCLUDED_PATHS = ["./node_modules", "./.git", "./src-tauri/target", "./src-tauri/gen", "./release"];

/**
 * macOS-only leftovers are left out.
 * `._*` are the AppleDouble entries bsdtar writes for extended attributes;
 * extracted on Linux they become real files that Tauri mistakes for config.
 */
const EXCLUDED_NAMES = ["._*", ".DS_Store"];

/** Working directory inside the container. */
const WORK_DIR = "/work";

/** npm cache location. Kept in a volume so installs are not repeated. */
const NPM_CACHE = "/npm-cache";

/** Where the Tauri CLI caches the Linux bundling tools. */
const TAURI_CACHE = "/root/.cache/tauri";

/** Config overlay used to switch the frontend build step off inside the container. */
const SKIP_FRONTEND_CONFIG = "/tmp/skip-frontend.json";

/** Arguments to put in front of a docker command. A context targets another daemon. */
function dockerArgs(context, args) {
    return context ? ["--context", context, ...args] : args;
}

export function dockerAvailable(context) {
    const result = spawnSync("docker", dockerArgs(context, ["info", "--format", "{{.ServerVersion}}"]), {
        encoding: "utf8"
    });

    return result.status === 0;
}

/** The docker platform matching the host architecture. Cross builds use this to avoid emulation. */
export function nativePlatform() {
    return process.arch === "arm64" ? "linux/arm64" : "linux/amd64";
}

/** Builds the image unless it is already there. */
export function ensureImage({ tag, dockerPlatform, contextDir, buildArgs = {}, context, rebuild = false }) {
    if (!rebuild) {
        const found = spawnSync("docker", dockerArgs(context, ["image", "inspect", tag]), {
            stdio: "ignore"
        });

        if (found.status === 0) {
            log.info(`reusing image ${tag}`);
            return;
        }
    }

    log.step(`building image ${tag} (${dockerPlatform})`);

    const argumentPairs = Object.entries(buildArgs)
        .flatMap(([name, value]) => ["--build-arg", `${name}=${value}`]);

    const result = spawnSync(
        "docker",
        dockerArgs(context, ["build", "--platform", dockerPlatform, ...argumentPairs, "-t", tag, contextDir]),
        { stdio: "inherit" }
    );

    if (result.status !== 0) {
        throw new Error(`image build failed (exit code ${result.status})`);
    }
}

/**
 * Builds in the container and extracts the bundle directory onto the host.
 *
 * @param {object} options
 * @param {string} options.tag             image to use
 * @param {string} options.dockerPlatform  container platform
 * @param {string} options.projectRoot     source location
 * @param {string} options.volumePrefix    prefix for the cache volume names
 * @param {string} options.cacheKey        distinguishes the target cache volume
 * @param {object} [options.env]           environment variables to pass in
 * @param {string} [options.context]       docker context to use
 * @param {string[]} options.buildArgs     arguments appended to `tauri`
 * @param {string} options.bundleParent    directory the bundle sits in, inside the container
 * @param {string} options.bundleDir       bundle directory to bring back
 * @param {string} options.outputParent    directory to extract into, on the host
 */
export function buildInContainer(options) {
    const scratch = mkdtempSync(join(tmpdir(), `${options.volumePrefix}-build-`));
    const sourcePath = join(scratch, "source.tar.gz");
    const artifactPath = join(scratch, "artifacts.tar.gz");

    try {
        packSource(options.projectRoot, sourcePath);
        runContainer(options, sourcePath, artifactPath);
        unpackArtifacts(artifactPath, options.outputParent);
    } finally {
        rmSync(scratch, { recursive: true, force: true });
    }
}

function packSource(projectRoot, target) {
    log.step("packing the source for the container");

    const excludes = [...EXCLUDED_PATHS, ...EXCLUDED_NAMES].map((path) => `--exclude=${path}`);

    // `--no-xattrs` keeps macOS extended attributes out of the archive, which
    // GNU tar on the other side would otherwise warn about once per file.
    const result = spawnSync("tar", ["-czf", target, "--no-xattrs", ...excludes, "-C", projectRoot, "."], {
        stdio: ["ignore", "ignore", "inherit"],
        // Keeps bsdtar from smuggling extended attributes in as AppleDouble entries.
        env: { ...process.env, COPYFILE_DISABLE: "1" }
    });

    if (result.status !== 0) {
        throw new Error("packing the source failed");
    }
}

function runContainer(options, sourcePath, artifactPath) {
    const volumes = [
        `${options.volumePrefix}-cargo-registry:/usr/local/cargo/registry`,
        `${options.volumePrefix}-cargo-git:/usr/local/cargo/git`,
        `${options.volumePrefix}-target-${options.cacheKey}:${WORK_DIR}/src-tauri/target`,
        `${options.volumePrefix}-npm-cache:${NPM_CACHE}`,
        `${options.volumePrefix}-xwin:/root/.cache/cargo-xwin`,
        `${options.volumePrefix}-tauri-cache:${TAURI_CACHE}`
    ];

    const mountArgs = volumes.flatMap((volume) => ["-v", volume]);
    const envArgs = Object.entries(options.env ?? {})
        .flatMap(([name, value]) => ["-e", `${name}=${value}`]);
    // The config overlay goes right after the subcommand: `--bundles` takes
    // several values, so nothing should follow it that clap could swallow.
    const [subcommand, ...rest] = options.buildArgs;
    const buildCommand = [
        "npx", "--no-install", "tauri", subcommand,
        "--config", SKIP_FRONTEND_CONFIG,
        ...rest
    ].join(" ");

    // The frontend was built on the host and shipped in the tar, so it is not
    // rebuilt here. That also sidesteps esbuild (a Go binary) dying inside an
    // emulated container.
    //
    // Build logs go to stderr; stdout is reserved for the artifact tar.
    const script = [
        "set -euo pipefail",
        `mkdir -p ${WORK_DIR}`,
        `tar -xzf - -C ${WORK_DIR}`,
        `cd ${WORK_DIR}`,
        `cat > ${SKIP_FRONTEND_CONFIG} <<'JSON'`,
        '{ "build": { "beforeBuildCommand": "" } }',
        "JSON",
        // Rosetta refuses to exec a static-pie binary whose EI_ABIVERSION is
        // not zero, and the AppImage type-2 magic writes "AI\\x02" over exactly
        // those bytes. Zeroing them leaves the tool runnable everywhere, and
        // the output AppImage is unaffected. The image ships a patched copy;
        // this catches an older one left behind in the cache volume.
        `for tool in ${TAURI_CACHE}/*.AppImage; do`,
        '    [ -e "$tool" ] || continue',
        `    printf '\\0\\0\\0' | dd of="$tool" bs=1 seek=8 conv=notrunc status=none`,
        "done",
        // The template does not commit its lockfile, so a plain install is the
        // normal path. When one is shipped anyway it may have been written on
        // another platform: npm has a long standing habit of leaving the other
        // platforms' optional binaries out of the lockfile, and `npm ci` then
        // fails on a package the container needs. Resolving from package.json
        // recovers, so the container only needs the CLI to be installable.
        `if [ ! -f package-lock.json ] || ! npm ci --cache ${NPM_CACHE} --no-audit --no-fund >&2; then`,
        `    npm install --cache ${NPM_CACHE} --no-audit --no-fund >&2`,
        "fi",
        `${buildCommand} >&2`,
        `tar -czf - -C ${options.bundleParent} ${options.bundleDir}`
    ].join("\n");

    log.step(`building in a container (${options.dockerPlatform}) — ${buildCommand}`);

    const input = openSync(sourcePath, "r");
    const output = openSync(artifactPath, "w");

    try {
        const result = spawnSync(
            "docker",
            dockerArgs(options.context, [
                "run", "--rm", "-i",
                "--platform", options.dockerPlatform,
                ...mountArgs,
                ...envArgs,
                options.tag,
                "bash", "-c", script
            ]),
            { stdio: [input, output, "inherit"] }
        );

        if (result.status !== 0) {
            throw new Error(`the container build failed (exit code ${result.status})`);
        }
    } finally {
        closeSync(input);
        closeSync(output);
    }
}

function unpackArtifacts(artifactPath, outputParent) {
    log.step(`extracting the artifacts into ${outputParent}`);

    mkdirSync(outputParent, { recursive: true });

    const result = spawnSync("tar", ["-xzf", artifactPath, "-C", outputParent], {
        stdio: "inherit"
    });

    if (result.status !== 0) {
        throw new Error("extracting the artifacts failed");
    }
}
