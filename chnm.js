import * as fs from 'fs';
import * as path from 'path';

const CURRENT_PROJECT_NAME = JSON.parse(fs.readFileSync('package.json', 'utf8')).name;
const NEW_PROJECT_NAME = process.argv[2];
const PATH_PACKAGE_JSON = path.join(process.cwd(), 'package.json');
const PATH_CARGO_TOML = path.join(process.cwd(), 'src-tauri', 'Cargo.toml');
const PATH_TAURI_CONF = path.join(process.cwd(), 'src-tauri', 'tauri.conf.json');
const PATH_MAIN_RS = path.join(process.cwd(), 'src-tauri', 'src', 'main.rs');
const PATH_LOGGER_RS = path.join(process.cwd(), 'src-tauri', 'src', 'logger.rs');

if (!NEW_PROJECT_NAME) {
    console.error('Please provide a new project name.');
    console.error('Usage: npm run chnm <new-project-name>');
    process.exit(1);
}

if (!CURRENT_PROJECT_NAME) {
    console.error('Current project name is not set. Please set it in the script.');
    process.exit(1);
}

if (CURRENT_PROJECT_NAME === NEW_PROJECT_NAME) {
    console.error('The new project name is the same as the current project name.');
    process.exit(1);
}

// Cargo/Rust crate identifiers can't contain hyphens — this mirrors how
// `cargo new <name>` itself derives a [lib]/[package] crate name.
const toSnakeCase = (name) => name.replace(/-/g, '_');

const CURRENT_LIB_NAME = `${toSnakeCase(CURRENT_PROJECT_NAME)}_lib`;
const NEW_LIB_NAME = `${toSnakeCase(NEW_PROJECT_NAME)}_lib`;

// Matches the reverse-DNS pattern this template already ships with
// (com.tauri-mantine-template.app) — adjust manually if you use a
// different domain/identifier scheme.
const CURRENT_IDENTIFIER = `com.${CURRENT_PROJECT_NAME}.app`;
const NEW_IDENTIFIER = `com.${NEW_PROJECT_NAME}.app`;

const replaceInFile = (filePath, searchValue, replaceValue) => {
    const fileContent = fs.readFileSync(filePath, 'utf8');
    const newContent = fileContent.replace(new RegExp(searchValue, 'g'), replaceValue);

    if (newContent === fileContent) {
        console.warn(`Warning: no match for "${searchValue}" in ${filePath} — check it manually.`);
    }

    fs.writeFileSync(filePath, newContent, 'utf8');
};

// package.json
replaceInFile(PATH_PACKAGE_JSON, `"name": "${CURRENT_PROJECT_NAME}"`, `"name": "${NEW_PROJECT_NAME}"`);

// Cargo.toml — [package] name and [lib] name (the actual Rust crate identifier)
replaceInFile(PATH_CARGO_TOML, `name = "${CURRENT_PROJECT_NAME}"`, `name = "${NEW_PROJECT_NAME}"`);
replaceInFile(PATH_CARGO_TOML, `name = "${CURRENT_LIB_NAME}"`, `name = "${NEW_LIB_NAME}"`);

// tauri.conf.json — productName, window title, bundle identifier
replaceInFile(PATH_TAURI_CONF, `"productName": "${CURRENT_PROJECT_NAME}"`, `"productName": "${NEW_PROJECT_NAME}"`);
replaceInFile(PATH_TAURI_CONF, `"title": "${CURRENT_PROJECT_NAME}"`, `"title": "${NEW_PROJECT_NAME}"`);
replaceInFile(PATH_TAURI_CONF, `"identifier": "${CURRENT_IDENTIFIER}"`, `"identifier": "${NEW_IDENTIFIER}"`);

// main.rs — entry point calls into the renamed lib crate
replaceInFile(PATH_MAIN_RS, `${CURRENT_LIB_NAME}::run\\(\\)`, `${NEW_LIB_NAME}::run()`);

// logger.rs — log target filter must match the renamed crate name, otherwise
// Debug-level app logs silently stop showing up in the log viewer after rename.
replaceInFile(PATH_LOGGER_RS, `"${CURRENT_LIB_NAME}"`, `"${NEW_LIB_NAME}"`);

console.log(`Project renamed: ${CURRENT_PROJECT_NAME} -> ${NEW_PROJECT_NAME}`);
console.log(`  lib crate:  ${CURRENT_LIB_NAME} -> ${NEW_LIB_NAME}`);
console.log(`  identifier: ${CURRENT_IDENTIFIER} -> ${NEW_IDENTIFIER}`);
