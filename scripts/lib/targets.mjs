/**
 * What can be built, how, and where each target leaves its artifacts.
 *
 * A target is built natively when `hosts` contains the current platform and
 * falls back to `container` otherwise. Only the desktop targets have a
 * container path: Android and iOS need SDKs that only exist on the host.
 *
 * Artifact rules are paths relative to the project root. `name` renames the
 * published copy, which the mobile targets need because their output file
 * names carry neither the product name nor the version.
 */

import { join } from "node:path";

import { androidEnvironment, iosEnvironment } from "./mobile.mjs";

/** Where the desktop bundles land. Container builds are extracted here too. */
export const BUNDLE_ROOT = join("src-tauri", "target", "release", "bundle");

export const TARGETS = {
    macos: {
        label: "macOS disk image",
        hosts: ["darwin"],
        buildArgs: ["build", "--bundles", "app", "dmg"],
        artifacts: [{ dir: join(BUNDLE_ROOT, "dmg"), extension: ".dmg" }]
    },
    windows: {
        label: "Windows installer",
        hosts: ["win32"],
        buildArgs: ["build", "--bundles", "nsis"],
        artifacts: [{ dir: join(BUNDLE_ROOT, "nsis"), extension: ".exe" }],
        container: {
            // A cross build needs no emulation, so the host architecture is used.
            platform: null,
            buildArgs: [
                "build",
                "--runner", "cargo-xwin",
                "--target", "x86_64-pc-windows-msvc",
                "--bundles", "nsis"
            ],
            bundleParent: "src-tauri/target/x86_64-pc-windows-msvc/release/bundle",
            bundleDir: "nsis",
            imageArgs: { INCLUDE_WINDOWS_TOOLCHAIN: "true" }
        }
    },
    linux: {
        label: "Linux AppImage",
        hosts: ["linux"],
        buildArgs: ["build", "--bundles", "appimage"],
        artifacts: [{ dir: join(BUNDLE_ROOT, "appimage"), extension: ".AppImage" }],
        container: {
            // The binary inside the AppImage has to be x86_64, so emulation is
            // unavoidable on Apple Silicon. A Rosetta backed VM is much faster
            // than plain QEMU here; see the README.
            platform: "linux/amd64",
            buildArgs: ["build", "--bundles", "appimage"],
            bundleParent: "src-tauri/target/release/bundle",
            bundleDir: "appimage",
            imageArgs: {}
        }
    },
    android: {
        label: "Android APK (unsigned)",
        hosts: ["darwin", "linux", "win32"],
        environment: androidEnvironment,
        project: { marker: join("src-tauri", "gen", "android"), initArgs: ["android", "init", "--ci"] },
        buildArgs: ["android", "build", "--apk", "--ci"],
        artifacts: [{
            dir: join("src-tauri", "gen", "android", "app", "build", "outputs", "apk", "universal", "release"),
            extension: ".apk",
            requireVersion: false,
            name: "{product}_{version}_android-universal.apk"
        }]
    },
    ios: {
        label: "iOS app (unsigned)",
        hosts: ["darwin"],
        environment: iosEnvironment,
        project: { marker: join("src-tauri", "gen", "apple"), initArgs: ["ios", "init", "--ci"] },
        buildArgs: ["ios", "build", "--no-sign", "--ci"],
        artifacts: [{
            dir: join("src-tauri", "gen", "apple", "build", "arm64"),
            extension: ".ipa",
            requireVersion: false,
            name: "{product}_{version}_ios-unsigned.ipa"
        }]
    }
};

/** Shorthands accepted by `--targets`. */
export const TARGET_GROUPS = {
    desktop: ["macos", "windows", "linux"],
    mobile: ["android", "ios"],
    all: Object.keys(TARGETS)
};

/** True when this platform cannot build the target natively. */
export function usesContainer(target, platform = process.platform) {
    return !target.hosts.includes(platform);
}

/** Every target this platform can produce one way or another. */
export function buildableTargets(platform = process.platform) {
    return Object.entries(TARGETS)
        .filter(([, target]) => target.hosts.includes(platform) || target.container)
        .map(([name]) => name);
}

/**
 * Decides what to build.
 * Without an explicit list only the desktop bundle for this host is built:
 * the mobile targets need SDKs that are not always installed.
 */
export function resolveTargets({ all = false, targets = null } = {}, platform = process.platform) {
    const buildable = buildableTargets(platform);

    if (all) {
        return buildable;
    }

    if (targets) {
        const expanded = [...new Set(targets.flatMap((name) => TARGET_GROUPS[name] ?? [name]))];

        for (const name of expanded) {
            if (!TARGETS[name]) {
                const known = [...Object.keys(TARGETS), ...Object.keys(TARGET_GROUPS)].join(", ");
                throw new Error(`unknown target: ${name} (${known})`);
            }

            if (!buildable.includes(name)) {
                throw new Error(`${name} cannot be built on ${platform}`);
            }
        }

        return expanded;
    }

    const native = buildable.filter((name) => TARGETS[name].hosts.includes(platform));

    if (native.length === 0) {
        throw new Error(`unsupported platform: ${platform}`);
    }

    return native.filter((name) => TARGET_GROUPS.desktop.includes(name));
}
