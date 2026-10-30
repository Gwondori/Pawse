// Rive AABB와 같은 모양의 사각형.
export interface Box {
    minX: number;
    minY: number;
    maxX: number;
    maxY: number;
}

// Rive Mat2D 중 가로 방향에 관여하는 성분.
export interface HorizontalMatrix {
    xx: number;
    yx: number;
    tx: number;
}

// 발 위치(x, y)를 아랫변 중앙으로 하는 그림 영역을 계산한다. aspect는 세로/가로 비율이다.
export function footBox(x: number, y: number, width: number, aspect: number): Box {
    const height = width * aspect;
    return {
        minX: x - width / 2,
        minY: y - height,
        maxX: x + width / 2,
        maxY: y,
    };
}

// 행렬이 그리는 결과를 centerX를 지나는 세로축 기준으로 scaleX배 한다.
// -1이면 좌우 반전이고, 1에서 -1로 바뀌는 중간값은 종이를 뒤집는 듯한 방향 전환이 된다.
export function scaleAboutX(matrix: HorizontalMatrix, centerX: number, scaleX: number): void {
    matrix.xx *= scaleX;
    matrix.yx *= scaleX;
    matrix.tx = centerX + scaleX * (matrix.tx - centerX);
}
