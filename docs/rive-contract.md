# 토끼 Rive 에셋 계약

오버레이(`src/lib/overlay/riveStage.ts`)가 토끼 `.riv` 파일에 기대하는 구조를 정리한다.
이름은 대소문자까지 일치해야 한다. 상수는 `src/lib/overlay/riveContract.ts`에 있다.

## 파일

- 경로: `public/rive/rabbit.riv` (앱에서는 `/rive/rabbit.riv`로 읽는다)
- 런타임: `@rive-app/webgl2-advanced` 2.44.2 (Rive Renderer, WebGL2). Vector Feathering을 쓸 수 있다.
- 파일이 없거나 아래 계약을 어기면 임시 네모 토끼로 그린다. 사유는 로그 뷰어에 `Rive`로 남는다.

## Artboard `Rabbit`

- 토끼는 오른쪽을 바라보게 그린다. 왼쪽은 코드가 좌우 반전으로 처리하며, 방향을 바꿀 때 0.16초 동안 뒤집히는 연출을 넣는다.
- artboard 아랫변이 바닥선, 가로 중앙이 발 중앙이다. 발이 아랫변에 정확히 닿게 배치한다.
- 귀와 꼬리를 포함한 전체가 artboard 안에 들어가야 한다.
- 화면 크기는 artboard 가로폭 기준이다. 어른 40pt, 새끼 24pt (`SimConfig::adult_size`, `SimConfig::baby_size`).
- 발밑 그림자(contact shadow)는 artboard에 포함한다. `fall` 동안은 숨기거나 옅게 한다.

## State machine `Behavior`

- 모든 동작 전환은 이 state machine 하나에서 한다.
- `idle`에는 숨쉬기, 귀 움직임, 눈 깜빡임 같은 미세 동작을 넣는다. 반복 간격은 state machine 안에서 처리하며 코드는 관여하지 않는다.

## View model (artboard의 기본 view model)

| 속성 | 타입 | 값 | 용도 |
|---|---|---|---|
| `pose` | enum | `idle`, `walk`, `fall`, `held` | 현재 자세. `held`는 마우스에 잡혀 매달린 자세이다 |
| `baby` | boolean | | 새끼 여부. 체형 비율 차이를 표현한다(크기 조절은 코드가 한다) |
| `furColor` | color | | 털색. 코드가 팔레트 색을 넣는다. 명암은 이 색 위에 겹치는 도형으로 표현한다 |
| `pattern` | enum | `solid`, `dutch`, `broken` | 무늬(흰 부분) |
| `land` | trigger | | `fall`에서 `idle`/`walk`로 바뀔 때(착지) 한 번 발생한다. 떨어지다 잡힌 경우에는 발생하지 않는다. 착지 찌그러짐에 사용한다 |

- 없는 속성은 무시되고 그 표현만 빠진다.
- 다음 단계에서 추가할 예정: `pet` trigger(쓰다듬기).

## 걷기(깡총) 애니메이션

- 제자리에서 뛴다. 몸 전체를 x 방향으로 옮기지 않는다. 이동은 코드가 한다.
- 한 주기는 0.5초이고, 한 주기 동안 가로폭의 0.8배만큼 나아가는 동작으로 만든다.
  이 값이 맞아야 발이 땅에 닿아 있는 동안 미끄러져 보이지 않는다.
- 값을 바꾸려면 `SimConfig::walk_cycle_seconds`, `SimConfig::walk_stride_ratio`를 함께 바꾼다.

## 확인 방법

- 트레이 메뉴의 "발판 표시"를 켜고 발이 선에 닿아 있는지 본다.
- 로그 뷰어에서 `Rive`로 검색해 에셋 로드 결과를 확인한다.

## 배포 전

- `tauri.conf.json`의 CSP를 정할 때 WebAssembly 컴파일을 위해 `script-src`에 `'wasm-unsafe-eval'`을 포함해야 한다.
