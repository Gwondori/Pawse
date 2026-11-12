/**
 * Command line options for the release script.
 *
 * Building is the default and uploading is not: producing installers is the
 * everyday use, while publishing them is a deliberate act that needs a token
 * and a pushed commit.
 */

/** Environment variable that selects the docker context for container builds. */
export const CONTEXT_VAR = "TAURI_RELEASE_DOCKER_CONTEXT";

/** macOS 공증에 쓸 notarytool 키체인 프로필 이름을 정하는 환경 변수. */
export const NOTARY_VAR = "TAURI_RELEASE_NOTARY_PROFILE";

export function parseArguments(argv, environment = process.env) {
    const options = {
        targets: null,
        all: false,
        tag: null,
        notesFile: null,
        dockerContext: environment[CONTEXT_VAR] ?? null,
        notaryProfile: environment[NOTARY_VAR] ?? null,
        build: true,
        upload: false,
        rebuildImage: false,
        draft: false,
        prerelease: false,
        allowDirty: false,
        force: false
    };

    for (let index = 0; index < argv.length; index += 1) {
        const argument = argv[index];

        switch (argument) {
            case "--targets":
                options.targets = argv[index += 1]?.split(",").map((item) => item.trim());
                break;
            case "--all":
                options.all = true;
                break;
            case "--tag":
                options.tag = argv[index += 1];
                break;
            case "--notes-file":
                options.notesFile = argv[index += 1];
                break;
            case "--no-build":
                options.build = false;
                break;
            case "--upload":
                options.upload = true;
                break;
            case "--docker-context":
                options.dockerContext = argv[index += 1];
                break;
            case "--notary-profile":
                options.notaryProfile = argv[index += 1];
                break;
            case "--rebuild-image":
                options.rebuildImage = true;
                break;
            case "--draft":
                options.draft = true;
                break;
            case "--prerelease":
                options.prerelease = true;
                break;
            case "--allow-dirty":
                options.allowDirty = true;
                break;
            case "--force":
                options.force = true;
                break;
            default:
                throw new Error(`unknown option: ${argument}`);
        }
    }

    return options;
}
