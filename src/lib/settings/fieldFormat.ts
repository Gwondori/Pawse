import type { FieldUnit, FieldView } from "../../types/settings";

// 설정 창 입력란 뒤에 붙는 단위.
const UNIT_SUFFIX: Record<FieldUnit, string> = {
    percent: "%",
    seconds: "초",
    minutes: "분",
    points: "pt",
    bodyRatio: "× 몸폭",
    speed: "pt/초",
    acceleration: "pt/초²",
    times: "번",
    pets: "마리",
};

// 백분율은 0~1 값을 100배해 보여 준다.
const PERCENT_SCALE = 100;
// 분 단위 값은 초로 저장하고 분으로 보여 준다.
const MINUTE_SCALE = 1 / 60;

export function unitSuffix(unit: FieldUnit): string {
    return UNIT_SUFFIX[unit];
}

function scaleOf(unit: FieldUnit): number {
    switch (unit) {
        case "percent":
            return PERCENT_SCALE;
        case "minutes":
            return MINUTE_SCALE;
        default:
            return 1;
    }
}

/** step의 소수 자릿수. 1e-7 같은 지수 표기도 센다. */
function decimalsOf(step: number): number {
    if (Number.isInteger(step)) {
        return 0;
    }
    const [mantissa, exponent] = step.toExponential().split("e");
    const fraction = mantissa.split(".")[1]?.length ?? 0;
    return Math.max(0, fraction - Number(exponent));
}

/** 입력란에 보여 줄 자릿수. 백분율은 100배한 step 기준이다. */
export function displayDecimals(field: Pick<FieldView, "unit" | "step">): number {
    return decimalsOf(field.step * scaleOf(field.unit));
}

/** 저장된 값을 입력란 값으로 바꾼다. 백분율 환산에서 생기는 0.1 + 0.2 같은 오차는 자릿수에 맞춰 반올림한다. */
export function toDisplay(field: Pick<FieldView, "unit" | "step">, value: number): number {
    return Number((value * scaleOf(field.unit)).toFixed(displayDecimals(field)));
}

/** 입력란 값을 저장할 값으로 바꾼다. */
export function fromDisplay(field: Pick<FieldView, "unit">, display: number): number {
    return display / scaleOf(field.unit);
}

/** 기본값과 다른지. Rust settings_service와 같은 허용 오차를 쓴다. */
export function isChanged(field: Pick<FieldView, "value" | "defaultValue">): boolean {
    return Math.abs(field.value - field.defaultValue) > 1e-9 * Math.max(1, Math.abs(field.defaultValue));
}

/** "기본값 30%"처럼 보여 줄 기본값. */
export function formatValue(field: Pick<FieldView, "unit" | "step">, value: number): string {
    const suffix = unitSuffix(field.unit);
    const number = toDisplay(field, value).toLocaleString("ko-KR", { maximumFractionDigits: displayDecimals(field) });
    return field.unit === "percent" ? `${number}${suffix}` : `${number} ${suffix}`;
}
