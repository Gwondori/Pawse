#!/usr/bin/env node

import sharp from 'sharp';
import fs from 'fs';
import path from 'path';
import { execSync } from 'child_process';
import { fileURLToPath } from 'url';
import pngToIco from 'png-to-ico';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);

const iconPath = process.argv[2];
const platform = process.platform;

if (!iconPath) {
    console.error('❌ Error: Image path required');
    console.error('Usage: npm run chicon <image file path>');
    process.exit(1);
}

if (!fs.existsSync(iconPath)) {
    console.error(`❌ Error: File not found: ${iconPath}`);
    process.exit(1);
}

const iconsDir = path.join(__dirname, 'src-tauri/icons');

const iconSizes = [
    { size: 32, name: '32x32.png' },
    { size: 128, name: '128x128.png' },
    { size: 256, name: '128x128@2x.png' },
    { size: 256, name: 'icon.png' },
    { size: 30, name: 'Square30x30Logo.png' },
    { size: 44, name: 'Square44x44Logo.png' },
    { size: 50, name: 'StoreLogo.png' },
    { size: 71, name: 'Square71x71Logo.png' },
    { size: 89, name: 'Square89x89Logo.png' },
    { size: 107, name: 'Square107x107Logo.png' },
    { size: 142, name: 'Square142x142Logo.png' },
    { size: 150, name: 'Square150x150Logo.png' },
    { size: 284, name: 'Square284x284Logo.png' },
    { size: 310, name: 'Square310x310Logo.png' },
];

async function generateIcons() {
    try {
        console.log(`🎨 Generating icons (Platform: ${platform})...`);
        const sourceImage = sharp(iconPath);

        for (const icon of iconSizes) {
            const outputPath = path.join(iconsDir, icon.name);
            await sourceImage
                .resize(icon.size, icon.size, {
                    fit: 'cover',
                    position: 'center',
                })
                .png()
                .toFile(outputPath);
            console.log(`✅ Created: ${icon.name}`);
        }

        // ICO 파일 생성 (ImageMagick)
        if (platform === 'win32') {
            try {
                const ico256Path = path.join(iconsDir, 'icon.png');
                const icoPath = path.join(iconsDir, 'icon.ico');

                const buf = await pngToIco([ico256Path]);
                fs.writeFileSync(icoPath, buf);
                console.log('✅ Created: icon.ico');
            } catch (e) {
                console.warn('⚠️  Could not create ICO file:', e.message);
            }
        }

        // ICNS 파일 생성 (macOS)
        if (platform === 'darwin') {
            try {
                const ico256Path = path.join(iconsDir, 'icon.png');
                const icnsPath = path.join(iconsDir, 'icon.icns');

                execSync(`sips -s format icns "${ico256Path}" --out "${icnsPath}"`, {
                    stdio: 'pipe',
                });
                console.log('✅ Created: icon.icns');
            } catch (e) {
                console.warn('⚠️  Could not create ICNS file:', e.message);
            }
        } else {
            console.log('⏭️  Skipping ICNS generation (macOS only)');
        }

        console.log('\n✨ Icon generation completed!');
    } catch (error) {
        console.error('❌ Error:', error.message);
        process.exit(1);
    }
}

generateIcons();
