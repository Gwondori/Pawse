const CHANNEL_MASK = 0xff;
const CHANNEL_MAX = 255;
const RED_SHIFT = 16;
const GREEN_SHIFT = 8;

export interface RgbParts {
    r: number;
    g: number;
    b: number;
}

// 0xRRGGBB 정수를 채널별 값으로 나눈다.
export function rgbParts(rgb: number): RgbParts {
    return {
        r: (rgb >> RED_SHIFT) & CHANNEL_MASK,
        g: (rgb >> GREEN_SHIFT) & CHANNEL_MASK,
        b: rgb & CHANNEL_MASK,
    };
}

// 각 채널에 factor를 곱한 CSS 색을 만든다. factor가 1보다 작으면 어두워진다.
export function cssColor(rgb: number, factor = 1): string {
    const { r, g, b } = rgbParts(rgb);
    const scale = (value: number) => Math.round(Math.min(CHANNEL_MAX, Math.max(0, value * factor)));
    return `rgb(${scale(r)}, ${scale(g)}, ${scale(b)})`;
}
