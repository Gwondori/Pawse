/** Extracts the pieces needed for Gitea API calls out of a git remote URL. */

/**
 * Accepts https, ssh:// and scp (git@host:owner/repo) forms.
 * ssh remotes are rewritten to https because the API lives there.
 */
export function parseRemote(url) {
    const trimmed = url.trim().replace(/\.git$/, "");

    if (/^https?:\/\//.test(trimmed)) {
        const parsed = new URL(trimmed);
        return { origin: parsed.origin, ...splitPath(parsed.pathname, url) };
    }

    const match = /^(?:ssh:\/\/)?(?:[^@/]+@)?([^/:]+)(?::\d+)?[:/](.+)$/.exec(trimmed);

    if (!match) {
        throw new Error(`could not parse the remote URL: ${url}`);
    }

    return { origin: `https://${match[1]}`, ...splitPath(match[2], url) };
}

/** parseRemote가 준 저장소의 Gitea API 주소. */
export function apiBase(remote) {
    return `${remote.origin}/api/v1/repos/${encodeURIComponent(remote.owner)}/${encodeURIComponent(remote.repo)}`;
}

function splitPath(path, url) {
    const segments = path.split("/").filter(Boolean);

    if (segments.length < 2) {
        throw new Error(`no repository in the remote URL: ${url}`);
    }

    return { owner: segments.at(-2), repo: segments.at(-1) };
}
