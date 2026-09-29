/**
 * Toolchain lookup for the mobile targets.
 *
 * Android and iOS are built natively (no container): both need SDKs that only
 * exist on the host. The point of this module is to fail with a message that
 * says what to install instead of letting gradle or xcodebuild fail deeper in.
 */

import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

/** Environment variables that may hold the Android SDK location, in order. */
const SDK_VARS = ["ANDROID_HOME", "ANDROID_SDK_ROOT"];

/** Environment variables that may hold the NDK location, in order. */
const NDK_VARS = ["NDK_HOME", "ANDROID_NDK_HOME", "ANDROID_NDK_ROOT"];

/** Where the SDK manager puts NDK installs, relative to the SDK root. */
const NDK_SUBDIR = "ndk";

function firstExistingPath(names) {
    for (const name of names) {
        const value = process.env[name];

        if (typeof value === "string" && value.length > 0 && existsSync(value)) {
            return value;
        }
    }

    return null;
}

/** Compares directory names like `27.0.12077973` numerically, newest first. */
function byVersionDescending(left, right) {
    const parse = (name) => name.split(".").map((part) => Number.parseInt(part, 10) || 0);
    const a = parse(left);
    const b = parse(right);

    for (let index = 0; index < Math.max(a.length, b.length); index += 1) {
        const difference = (b[index] ?? 0) - (a[index] ?? 0);

        if (difference !== 0) {
            return difference;
        }
    }

    return 0;
}

/** Picks the newest NDK installed under the SDK root. */
function findNdk(sdkRoot) {
    const parent = join(sdkRoot, NDK_SUBDIR);

    if (!existsSync(parent)) {
        return null;
    }

    const versions = readdirSync(parent, { withFileTypes: true })
        .filter((entry) => entry.isDirectory())
        .map((entry) => entry.name)
        .sort(byVersionDescending);

    return versions.length > 0 ? join(parent, versions[0]) : null;
}

function commandExists(command, args) {
    return spawnSync(command, args, { stdio: "ignore" }).status === 0;
}

/**
 * Environment the Android build needs on top of the current one.
 * The NDK is looked up under the SDK root when no variable points at it, which
 * is the usual state after installing it from Android Studio.
 */
export function androidEnvironment() {
    const sdkRoot = firstExistingPath(SDK_VARS);

    if (!sdkRoot) {
        throw new Error(
            `the Android SDK was not found. Install it and set ${SDK_VARS[0]} `
            + "(Android Studio: Settings > Languages & Frameworks > Android SDK)"
        );
    }

    const ndkRoot = firstExistingPath(NDK_VARS) ?? findNdk(sdkRoot);

    if (!ndkRoot) {
        throw new Error(
            `the Android NDK was not found under ${join(sdkRoot, NDK_SUBDIR)}. `
            + `Install it from the SDK manager or set ${NDK_VARS[0]}`
        );
    }

    if (!commandExists("java", ["-version"])) {
        throw new Error("java was not found on PATH. gradle needs a JDK (17 or newer)");
    }

    return { ANDROID_HOME: sdkRoot, ANDROID_SDK_ROOT: sdkRoot, NDK_HOME: ndkRoot };
}

/** Checks that Xcode is usable. iOS builds only run on macOS. */
export function iosEnvironment() {
    if (!commandExists("xcodebuild", ["-version"])) {
        throw new Error(
            "xcodebuild was not found. Install Xcode and run "
            + "`sudo xcode-select -s /Applications/Xcode.app` once"
        );
    }

    // Xcode 27 installs no iOS simulator runtime by default, and the tauri
    // CLI then refuses to build with a bare "iOS platform not installed".
    const runtimes = spawnSync("xcrun", ["simctl", "list", "runtimes"], { encoding: "utf8" });

    if (runtimes.status !== 0 || !runtimes.stdout.includes("iOS")) {
        throw new Error(
            "no iOS simulator runtime is installed. Run "
            + "`xcodebuild -downloadPlatform iOS` once (~8 GB download)"
        );
    }

    return {};
}

/**
 * Makes the generated iOS Xcode project honor tauri.conf.json.
 *
 * tauri-cli 2.11.5 ignores several config values when it generates gen/apple:
 * it hardcodes deployment target 14.0 (Xcode 27 wants 15.0), drops the last
 * segment of a four-part identifier, and never writes a development team.
 * It also runs build phases through a login-less PATH. Re-applying the config
 * to the generated files right after `ios init` (and before every other ios
 * command) keeps the project buildable without manual steps; each patch is a
 * no-op once the value already matches.
 */
export function patchIosDeploymentTarget(projectRoot, log = console.log) {
    const confPath = join(projectRoot, "src-tauri", "tauri.conf.json");
    const conf = JSON.parse(readFileSync(confPath, "utf8"));
    const minVersion = conf.bundle?.iOS?.minimumSystemVersion;

    if (!minVersion) {
        throw new Error("bundle.iOS.minimumSystemVersion is not set in tauri.conf.json");
    }

    const apple = join(projectRoot, "src-tauri", "gen", "apple");
    const xcodeproj = readdirSync(apple).find((name) => name.endsWith(".xcodeproj"));

    if (!xcodeproj) {
        throw new Error(`no .xcodeproj under ${apple}; run \`tauri ios init\` first`);
    }

    const pbxproj = join(apple, xcodeproj, "project.pbxproj");
    const projectYml = join(apple, "project.yml");

    const patches = [
        {
            path: pbxproj,
            pattern: /IPHONEOS_DEPLOYMENT_TARGET = [0-9.]+/g,
            replacement: `IPHONEOS_DEPLOYMENT_TARGET = ${minVersion}`
        },
        {
            // Only read when the project is regenerated; patched to stay consistent.
            path: projectYml,
            pattern: /^(\s*iOS:)\s*[0-9.]+\s*$/m,
            replacement: `$1 ${minVersion}`
        }
    ];

    for (const { path, pattern, replacement } of patches) {
        const before = readFileSync(path, "utf8");
        const after = before.replace(pattern, replacement);

        writeFileSync(path, after);
        log(`${path.slice(apple.length + 1)}: deployment target ${minVersion}${before === after ? " (already set)" : ""}`);
    }

    patchIosBundleIdentity(pbxproj, projectYml, conf.identifier, conf.bundle?.iOS?.developmentTeam, log);
    patchIosBuildScriptPath(pbxproj, log);
}

/**
 * Forces the generated project to use the config identifier and, when set,
 * bundle.iOS.developmentTeam.
 *
 * The CLI turns a four-part identifier like com.example.app.dev into
 * com.example.app and writes no team, so a distinct dev bundle id and signing
 * would not survive regeneration. Rewriting the generated files keeps the
 * identifier intact and bakes the team in for both CLI and Xcode builds.
 */
function patchIosBundleIdentity(pbxprojPath, ymlPath, identifier, team, log = console.log) {
    if (!identifier) {
        return;
    }

    let pbx = readFileSync(pbxprojPath, "utf8");

    // Drop any prior signing lines first so repeated runs converge.
    pbx = pbx.replace(/^\s*DEVELOPMENT_TEAM = .*;\n/gm, "");
    pbx = pbx.replace(/^\s*CODE_SIGN_STYLE = .*;\n/gm, "");

    pbx = pbx.replace(/^(\s*)PRODUCT_BUNDLE_IDENTIFIER = .*;/gm, (match, indent) => {
        let block = `${indent}PRODUCT_BUNDLE_IDENTIFIER = ${identifier};`;

        if (team) {
            block += `\n${indent}DEVELOPMENT_TEAM = ${team};`;
            block += `\n${indent}CODE_SIGN_STYLE = Automatic;`;
        }

        return block;
    });

    writeFileSync(pbxprojPath, pbx);
    log(`project.pbxproj: bundle id ${identifier}${team ? `, team ${team}` : ""}`);

    // Keep project.yml consistent for a regeneration through xcodegen.
    const prefix = identifier.includes(".") ? identifier.slice(0, identifier.lastIndexOf(".")) : identifier;
    let yml = readFileSync(ymlPath, "utf8");
    yml = yml.replace(/^(\s*bundleIdPrefix:).*$/m, `$1 ${prefix}`);
    yml = yml.replace(/^(\s*PRODUCT_BUNDLE_IDENTIFIER:).*$/m, `$1 ${identifier}`);
    writeFileSync(ymlPath, yml);
}

/**
 * Prepends a PATH lookup to the "Build Rust Code" script phase.
 *
 * Xcode launched from the Dock runs build phases with a minimal PATH that has
 * neither the nvm/Homebrew node nor cargo, so the phase dies with
 * `npm: command not found`. Injecting the lookup lets a plain Run in Xcode
 * work without launching it from a terminal. Idempotent via a marker; the
 * lookup itself is machine-agnostic (nvm or Homebrew, Apple Silicon or Intel).
 */
function patchIosBuildScriptPath(pbxprojPath, log = console.log) {
    const MARKER = "tmpl:path-fix";
    const text = readFileSync(pbxprojPath, "utf8");

    if (text.includes(MARKER)) {
        log("project.pbxproj: build-script PATH (already set)");
        return;
    }

    // Real shell lines; escaped to pbxproj string form below.
    const preambleLines = [
        `# ${MARKER} - Xcode from the Dock has a minimal PATH; find node and cargo.`,
        'export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"',
        'if ! command -v node >/dev/null 2>&1 && [ -d "$HOME/.nvm/versions/node" ]; then export PATH="$(ls -td "$HOME"/.nvm/versions/node/*/bin 2>/dev/null | head -1):$PATH"; fi'
    ];
    const escape = (line) => line.replace(/\\/g, "\\\\").replace(/"/g, '\\"');
    const preamble = preambleLines.map(escape).join("\\n") + "\\n";

    // Inject into the shellScript that runs xcode-script (the Build Rust Code phase).
    let injected = false;
    const patched = text.replace(/shellScript = "((?:[^"\\]|\\.)*)";/g, (match, body) => {
        if (injected || !body.includes("xcode-script")) {
            return match;
        }

        injected = true;
        return `shellScript = "${preamble}${body}";`;
    });

    if (!injected) {
        throw new Error("no Build Rust Code script phase found in " + pbxprojPath);
    }

    writeFileSync(pbxprojPath, patched);
    log("project.pbxproj: build-script PATH injected");
}
