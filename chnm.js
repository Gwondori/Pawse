import * as fs from 'fs';
import * as path from 'path';

const CURRENT_PROJECT_NAME = JSON.parse(fs.readFileSync('package.json', 'utf8')).name;
const NEW_PROJECT_NAME = process.argv[2];
const PATH_PACKAGE_JSON = path.join(process.cwd(), 'package.json');
const PATH_CARGO_TOML = path.join(process.cwd(), 'src-tauri', 'Cargo.toml');
const PATH_TAURI_CONF = path.join(process.cwd(), 'src-tauri', 'tauri.conf.json');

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

const replaceInFile = (filePath, searchValue, replaceValue) => {
    const fileContent = fs.readFileSync(filePath, 'utf8');
    const newContent = fileContent.replace(new RegExp(searchValue, 'g'), replaceValue);

    fs.writeFileSync(filePath, newContent, 'utf8');
};

// package.json
replaceInFile(PATH_PACKAGE_JSON, `"name": "${CURRENT_PROJECT_NAME}"`, `"name": "${NEW_PROJECT_NAME}"`);

// Cargo.toml
replaceInFile(PATH_CARGO_TOML, `name = "${CURRENT_PROJECT_NAME}"`, `name = "${NEW_PROJECT_NAME}"`);

// tauri.conf.json
replaceInFile(PATH_TAURI_CONF, `"productName": "${CURRENT_PROJECT_NAME}"`, `"productName": "${NEW_PROJECT_NAME}"`);

replaceInFile(PATH_TAURI_CONF, `"title": "${CURRENT_PROJECT_NAME}"`, `"title": "${NEW_PROJECT_NAME}"`);

console.log('Project name changed successfully!');

