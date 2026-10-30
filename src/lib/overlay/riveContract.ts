// docs/rive-contract.md 에 정리한 토끼 Rive 에셋 계약.

export const RIVE_ASSET_URL = "/rive/rabbit.riv";
export const ARTBOARD_NAME = "Rabbit";
export const STATE_MACHINE_NAME = "Behavior";

// 기본 view model 속성 이름.
export const PROP_POSE = "pose";
export const PROP_BABY = "baby";
export const PROP_FUR_COLOR = "furColor";
export const PROP_PATTERN = "pattern";
export const PROP_LAND = "land";

// .riv 파일은 이 4바이트로 시작한다.
const RIVE_FILE_SIGNATURE = "RIVE";

// 개발 서버는 없는 파일 요청에 index.html을 돌려줄 수 있으므로 내용으로 .riv 여부를 확인한다.
export function hasRiveSignature(bytes: Uint8Array): boolean {
    const head = new TextDecoder().decode(bytes.subarray(0, RIVE_FILE_SIGNATURE.length));
    return head === RIVE_FILE_SIGNATURE;
}
