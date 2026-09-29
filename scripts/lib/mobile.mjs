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
 * Rewrites the deployment target in the generated Xcode project.
 *
 * tauri-cli 2.11.5 ignores `bundle.iOS.minimumSystemVersion` when it
 * generates gen/apple and hardcodes 14.0, which Xcode 27 refuses (15.0 is
 * the floor). Patching the generated files right after `ios init` keeps the
 * project buildable; once the CLI honors the setting this becomes a no-op.
 */
export function patchIosDeploymentTarget(projectRoot, log = console.log) {
    const confPath = join(projectRoot, "src-tauri", "tauri.conf.json");
    const minVersion = JSON.parse(readFileSync(confPath, "utf8")).bundle?.iOS?.minimumSystemVersion;

    if (!minVersion) {
        throw new Error("bundle.iOS.minimumSystemVersion is not set in tauri.conf.json");
    }

    const apple = join(projectRoot, "src-tauri", "gen", "apple");
    const xcodeproj = readdirSync(apple).find((name) => name.endsWith(".xcodeproj"));

    if (!xcodeproj) {
        throw new Error(`no .xcodeproj under ${apple}; run \`tauri ios init\` first`);
    }

    const patches = [
        {
            path: join(apple, xcodeproj, "project.pbxproj"),
            pattern: /IPHONEOS_DEPLOYMENT_TARGET = [0-9.]+/g,
            replacement: `IPHONEOS_DEPLOYMENT_TARGET = ${minVersion}`
        },
        {
            // Only read when the project is regenerated; patched to stay consistent.
            path: join(apple, "project.yml"),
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
}
