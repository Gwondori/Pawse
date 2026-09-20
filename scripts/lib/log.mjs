/**
 * Minimal logger for the release script.
 * Progress goes to stderr and only final results go to stdout, so the output
 * stays usable when the script is piped into something else.
 */

const USE_COLOR = process.stderr.isTTY === true && process.env.NO_COLOR === undefined;

const COLORS = {
    STEP: "\u001b[36m",
    INFO: "\u001b[0m",
    WARN: "\u001b[33m",
    ERROR: "\u001b[31m"
};

const RESET = "\u001b[0m";

function emit(level, message) {
    const label = USE_COLOR ? `${COLORS[level]}${level}${RESET}` : level;
    process.stderr.write(`[${label}] ${message}\n`);
}

export const log = {
    step: (message) => emit("STEP", message),
    info: (message) => emit("INFO", message),
    warn: (message) => emit("WARN", message),
    error: (message) => emit("ERROR", message)
};

/** A result value that can be piped into another command. */
export function output(message) {
    process.stdout.write(`${message}\n`);
}
