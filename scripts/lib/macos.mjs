/**
 * macOS 설치 파일의 서명, 공증, 검사.
 *
 * 서명 인증서는 이 순서로 고른다.
 *   1. 환경 변수 APPLE_SIGNING_IDENTITY가 있으면 그 이름을 쓴다.
 *   2. 없으면 키체인에서 "Developer ID Application" 인증서를 찾는다. 하나뿐일 때만 고른다.
 *   3. 둘 다 없으면 tauri.conf.json의 임시 서명("-")을 그대로 쓴다.
 * 임시 서명한 앱은 받은 사람이 처음 한 번 시스템 설정 > 개인정보 보호 및 보안에서 "그래도 열기"를 눌러야 열린다.
 * Developer ID로 서명하고 공증까지 받으면 경고 없이 열린다.
 *
 * 공증은 notarytool의 키체인 프로필로 받는다. 자격 증명은 키체인에만 두고 스크립트나 환경 변수에 두지 않는다.
 * App Store Connect 팀 API 키(권한 Developer)를 쓴다. 키 내용이 키체인에 복사되므로 저장한 뒤 .p8 파일은 지워도 된다.
 *   xcrun notarytool store-credentials <프로필 이름> --key <.p8 경로> --key-id <Key ID> --issuer <Issuer ID>
 * Apple ID와 앱 암호(--apple-id, --team-id)로도 되지만, 앱 암호는 iCloud 메일·연락처에도 쓰이는 자격이다.
 *
 * 링커가 실행 파일에만 붙인 서명은 앱 묶음(Info.plist, 리소스)을 덮지 않는다.
 * 그런 앱을 내려받으면 macOS가 "손상됨"으로 판정하고 휴지통으로 보내라고만 한다(v0.1.0, v0.2.0에서 겪음).
 * inspectDiskImage는 업로드 전에 이런 dmg를 걸러낸다.
 */

import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { mkdtemp, readdir, rm, rmdir, symlink } from "node:fs/promises";
import { tmpdir } from "node:os";
import { basename, delimiter, join } from "node:path";

/** 서명 인증서 이름을 정하는 환경 변수. tauri CLI도 같은 이름을 읽는다. */
export const IDENTITY_VAR = "APPLE_SIGNING_IDENTITY";

/** tauri 설정에서 임시 서명을 뜻하는 값. */
export const ADHOC_IDENTITY = "-";

/** 배포용 서명 인증서 이름의 앞부분. */
const DEVELOPER_ID_PREFIX = "Developer ID Application:";

/** `security find-identity -v -p codesigning` 출력에서 Developer ID 인증서 이름만 뽑는다. */
export function parseDeveloperIds(text) {
    const names = [];

    for (const line of text.split("\n")) {
        const match = line.match(/^\s*\d+\)\s+[0-9A-Fa-f]+\s+"([^"]+)"/);

        if (match && match[1].startsWith(DEVELOPER_ID_PREFIX)) {
            names.push(match[1]);
        }
    }

    return [...new Set(names)];
}

/**
 * 쓸 서명 인증서 이름을 고른다. 고를 것이 없으면 null이고, 이때는 설정의 임시 서명을 쓴다.
 * identitiesText는 security find-identity의 출력이다. 테스트에서 넘길 수 있게 인자로 받는다.
 */
export function pickSigningIdentity(environment, identitiesText) {
    const chosen = environment[IDENTITY_VAR]?.trim();

    if (chosen) {
        return chosen;
    }

    const found = parseDeveloperIds(identitiesText);

    if (found.length > 1) {
        throw new Error(
            `several Developer ID certificates are in the keychain (${found.join(", ")}). `
            + `Pick one with ${IDENTITY_VAR}`
        );
    }

    return found[0] ?? null;
}

/** 키체인의 코드 서명 인증서 목록. 읽지 못하면 빈 문자열이다. */
export function listSigningIdentities() {
    const result = spawnSync("security", ["find-identity", "-v", "-p", "codesigning"], { encoding: "utf8" });
    return result.status === 0 ? result.stdout : "";
}

/** 임시 서명이 아니라 키체인 인증서로 서명하는지. */
export function usesCertificate(identity) {
    return typeof identity === "string" && identity.length > 0 && identity !== ADHOC_IDENTITY;
}

/**
 * tauri build에 덧붙일 인자. 설정 파일의 임시 서명을 고른 인증서로 바꾼다.
 * 환경 변수 대신 --config로 넘겨서 설정 파일 값과 어느 쪽이 이기는지에 기대지 않는다.
 */
export function tauriSigningArgs(identity) {
    if (!identity) {
        return [];
    }

    return ["--config", JSON.stringify({ bundle: { macOS: { signingIdentity: identity } } })];
}

/**
 * tauri는 서명하기 전에 `xattr -crs <앱>`으로 확장 속성을 지운다. -r은 macOS 기본 xattr에만 있다.
 * PATH 앞쪽에 파이썬 xattr 패키지(pyenv, Homebrew 등)가 있으면 그것이 불려 빌드가 실패한다.
 * 시스템 기본 PATH(getconf PATH)의 xattr만 가리키는 폴더를 PATH 맨 앞에 붙여 xattr 하나만 바꾼다.
 * 빌드가 끝나면 돌려준 cleanup으로 그 폴더를 지운다.
 */
export async function systemXattrEnvironment(environment) {
    const configured = spawnSync("getconf", ["PATH"], { encoding: "utf8" });
    const directories = configured.status === 0 ? configured.stdout.trim().split(delimiter) : [];
    const system = directories.map((directory) => join(directory, "xattr")).find((path) => existsSync(path));

    if (!system) {
        return { environment: {}, cleanup: async () => {} };
    }

    const directory = await mkdtemp(join(tmpdir(), "release-tools-"));
    await symlink(system, join(directory, "xattr"));

    return {
        environment: { PATH: [directory, environment.PATH].filter(Boolean).join(delimiter) },
        // 링크만 든 폴더다. rm은 링크를 따라가지 않고 링크 자체를 지운다.
        cleanup: () => rm(directory, { recursive: true, force: true })
    };
}

/** notarytool --output-format json 출력에서 제출 번호와 결과를 읽는다. */
export function parseNotaryResult(text) {
    const lines = text.split("\n").map((line) => line.trim()).filter((line) => line.startsWith("{"));

    for (const line of lines.reverse()) {
        try {
            const data = JSON.parse(line);
            return { id: data.id ?? null, status: data.status ?? null };
        } catch {
            // JSON이 아닌 줄은 건너뛴다.
        }
    }

    return { id: null, status: null };
}

/** dmg 자체에도 서명한다. 공증을 받든 안 받든 Developer ID로 서명할 때는 한다. */
export function signDiskImage(path, identity) {
    runChecked("codesign", ["--force", "--timestamp", "--sign", identity, path]);
}

/**
 * dmg를 공증에 내고 결과가 나오면 공증 표(ticket)를 붙인다.
 * dmg 안의 앱도 같은 제출로 공증되므로 앱을 따로 내지 않는다.
 */
export function notarizeDiskImage(path, profile) {
    const submitted = capture("xcrun", [
        "notarytool", "submit", path,
        "--keychain-profile", profile,
        "--wait",
        "--output-format", "json"
    ]);
    const result = parseNotaryResult(submitted.stdout);

    if (result.status !== "Accepted") {
        const detail = result.status ?? firstLine(submitted.stderr) ?? `exit code ${submitted.status}`;
        const hint = result.id ? `. Details: xcrun notarytool log ${result.id} --keychain-profile ${profile}` : "";
        throw new Error(`notarizing ${basename(path)} failed (${detail})${hint}`);
    }

    runChecked("xcrun", ["stapler", "staple", path]);
    return result.id;
}

/** `codesign --display --verbose=2` 출력(stderr)에서 서명 종류를 읽는다. */
export function parseSignature(text) {
    const lines = text.split("\n").map((line) => line.trim());
    const value = (key) => {
        const line = lines.find((item) => item.startsWith(`${key}=`));
        return line ? line.slice(key.length + 1) : null;
    };
    const team = value("TeamIdentifier");

    return {
        adhoc: value("Signature") === "adhoc",
        authority: value("Authority"),
        team: team === "not set" ? null : team,
        runtime: /flags=0x[0-9a-f]+\([^)]*\bruntime\b[^)]*\)/.test(text)
    };
}

/**
 * dmg가 멀쩡한지, 안에 든 앱의 서명이 온전한지 본다. 서명이 깨졌으면 예외를 던진다.
 * 앱마다 { app, adhoc, authority, team, runtime, accepted, stapled }를 돌려준다.
 *   accepted: Gatekeeper가 처음 실행을 그냥 허락하는지(공증된 Developer ID만 true)
 *   stapled: dmg에 공증 표가 붙었는지
 */
export async function inspectDiskImage(path) {
    const name = basename(path);
    const verified = capture("hdiutil", ["verify", "-quiet", path]);

    if (verified.status !== 0) {
        throw new Error(`${name}: the disk image is corrupt (${firstLine(verified.stderr) ?? "hdiutil verify failed"})`);
    }

    const stapled = capture("xcrun", ["stapler", "validate", "-q", path]).status === 0;
    const mountPoint = await mkdtemp(join(tmpdir(), "release-dmg-"));
    const attached = capture("hdiutil", [
        "attach", "-quiet", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint", mountPoint, path
    ]);

    if (attached.status !== 0) {
        await rmdir(mountPoint).catch(() => {});
        throw new Error(`${name}: could not be mounted (${firstLine(attached.stderr) ?? "hdiutil attach failed"})`);
    }

    try {
        const apps = (await readdir(mountPoint)).filter((entry) => entry.endsWith(".app"));

        if (apps.length === 0) {
            throw new Error(`${name} holds no .app`);
        }

        return apps.map((app) => ({ ...inspectApp(join(mountPoint, app)), stapled }));
    } finally {
        detach(mountPoint);
        // 비어 있을 때만 지운다. 분리에 실패했으면 마운트된 내용을 건드리지 않고 남겨 둔다.
        await rmdir(mountPoint).catch(() => {});
    }
}

function inspectApp(appPath) {
    const app = basename(appPath);
    const verified = capture("codesign", ["--verify", "--deep", "--strict", "--verbose=2", appPath]);

    if (verified.status !== 0) {
        throw new Error(
            `${app}: the code signature is broken (${firstLine(verified.stderr) ?? "codesign --verify failed"}). `
            + "macOS would call the downloaded app damaged and offer to move it to the Trash"
        );
    }

    const displayed = capture("codesign", ["--display", "--verbose=2", appPath]);
    const assessed = capture("spctl", ["--assess", "--type", "execute", appPath]);

    return { app, ...parseSignature(displayed.stderr), accepted: assessed.status === 0 };
}

function detach(mountPoint) {
    if (capture("hdiutil", ["detach", "-quiet", mountPoint]).status === 0) {
        return;
    }

    capture("hdiutil", ["detach", "-quiet", "-force", mountPoint]);
}

function capture(command, args) {
    const result = spawnSync(command, args, { encoding: "utf8" });

    if (result.error) {
        throw new Error(`${command} could not be run: ${result.error.message}`);
    }

    return result;
}

function runChecked(command, args) {
    const result = capture(command, args);

    if (result.status !== 0) {
        const detail = firstLine(result.stderr) ?? `exit code ${result.status}`;
        throw new Error(`${command} ${args[0]} failed: ${detail}`);
    }

    return result;
}

function firstLine(text) {
    const line = (text ?? "").split("\n").map((item) => item.trim()).find((item) => item.length > 0);
    return line ?? null;
}
