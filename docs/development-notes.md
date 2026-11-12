# 개발 노트

작업을 이어서 할 때 가장 먼저 읽는 문서다. 지금 상태, 사용자와 정한 원칙, 다음 할 일을 적는다.
작업을 마치면 "현재 상태"와 "다음 할 일"을 고친다.

기준일: 2026-11-12

## 한눈에 보기

macOS용 데스크톱 펫이다. 모니터마다 투명한 오버레이 창을 하나씩 띄우고 그 위에 토끼를 그린다.
토끼는 창 윗변, Dock 윗변, 화면 아랫변을 발판 삼아 걷고, 떨어지고, 마우스로 들어 옮길 수 있다.

```
Rust 루프 (16ms마다, habitat/service/runner.rs)
  창 목록(33ms)·Dock(500ms)·커서 읽기 → 발판 계산 (world/)
  → 커서 처리: 잡기/놓기/클릭, 쓰다듬기용 커서 위치 (habitat/service/pointer_service.rs)
  → 무리 진행: 쓰다듬기 판정, 커서 킁킁 반응, 펫끼리 상호작용, 이웃 간격을 고려한 행동과 물리 (pet/)
  → 모니터별 스냅샷(위치, 자세) → Channel
오버레이 (src/pages/Overlay.tsx)
  → 스냅샷 사이 보간과 방향 전환 (lib/overlay/motion.ts)
  → 스프라이트로 그리기 (lib/overlay/spriteStage.ts, 설정 해석은 spriteManifest.ts)
```

## 코드 지도

| 위치 | 하는 일 |
|---|---|
| `src-tauri/src/habitat/` | 루프, 오버레이 창, 트레이 메뉴, 커서 입력, 스냅샷 |
| `src-tauri/src/pet/` | 펫 모델과 설정(`model/config.rs`의 `SimConfig`), 행동(`behavior_service`), 물리(`physics_service`), 무리 전체(`colony_service`) |
| `src-tauri/src/pet/service/social_service.rs`, `spacing_service.rs` | 두 개체의 공동 행동과 중단·재시도 대기, 몸폭에 따른 이동·착지 공간과 뛰어넘기 구간 확보 |
| `src-tauri/src/world/` | 창·Dock·모니터에서 발판 만들기. OS별 창 목록은 `adapter/macos.rs`, `adapter/windows.rs` |
| `src-tauri/src/settings/` | 설정 창. 설정 파일 읽기·쓰기(`adapter/settings_file.rs`), 자동 실행(`adapter/autostart.rs`), 값 검사(`service/settings_service.rs`), 커맨드와 창 열기(`controller/`) |
| `src-tauri/src/settings/service/sim_fields.rs` | 설정 창에 보이는 `SimConfig` 수치 목록. 이름·설명·범위·단위·잠금과 읽기·쓰기를 한곳에 둔다 |
| `src/pages/Settings.tsx`, `src/components/settings/`, `src/lib/settings/` | 설정 화면(기본·고급 탭), 수치 입력란, 단위·백분율 변환 |
| `src-tauri/src/*/adapter/` | OS 입출력. macOS(`macos*.rs`), Windows(`windows*.rs`), 그 밖의 플랫폼은 빈 구현(`noop.rs`) |
| `src/lib/overlay/` | 보간, 스프라이트 설정 해석, 그리기, 에셋이 없을 때 쓰는 대체 그림 |
| `src/types/overlay.ts` | 스냅샷 타입. `src-tauri/src/habitat/model/dto.rs`와 맞춰야 한다 |
| `public/sprites/` | 앱이 읽는 그림. `sprite.json`이 자세와 그림을 잇는다 |
| `assets/sprites/rabit/` | 토끼 원본 시트. 빌드에 들어가지 않는다 |
| `assets/sprites/models/` | 강아지 모델 원화(누렁이, 말티즈). 시트를 만들 때 기준으로 쓴다. 빌드에 들어가지 않는다 |
| `scripts/sprites/clean_sheets.py` | 원본 시트를 앱용으로 정리한다 |
| `scripts/icons/make_app_icon.py` | 대기 자세 첫 칸으로 앱 아이콘 원본을 만든다 |
| `docs/sprite-contract.md` | `sprite.json` 형식 |
| `docs/puppy-sprite-plan.md` | 강아지 시트 제작 계획(동작 목록, 칸 구성, 그리는 규칙) |
| `docs/release-notes/` | 릴리스 노트(영어, Gitea 릴리스 본문). 올릴 때 `npm run release -- --targets macos,windows --upload --notes-file docs/release-notes/v<버전>.md` |

## 실행과 검증

- 실행: `npm install` 후 `npm run tauri dev`
- 타입 검사: `npx tsc --noEmit -p .`
- 테스트: `npm test` (프런트엔드, vitest), `npm run test:rust` (시뮬레이션, cargo test)
- 스프라이트 정리: `python3 scripts/sprites/clean_sheets.py` (numpy, scipy, Pillow 필요). 결과를 스스로 검증하고, 틀리면 실패로 끝난다.
- 릴리스는 `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`의 버전과 변경 내용을 먼저 커밋·푸시한 뒤 그 커밋에서 빌드한다.
  테스트 → 설치 파일 빌드 → SHA-256·DMG 검증 → 릴리스 노트와 함께 업로드 → 원격 파일 재다운로드 검증 순서다.
  `release.mjs`는 macOS dmg를 모을 때마다(`--no-build` 포함) 마운트해서 앱 서명을 검사하고, 깨졌으면 멈춘다.
  서명 인증서 고르기와 공증은 `scripts/lib/macos.mjs`와 README의 "macOS signing and notarization"에 있다.
  토큰 파일은 읽어서 업로드 프로세스의 `GITEA_TOKEN`으로만 전달하고, 내용은 출력하거나 커밋하지 않는다.
- 앱 아이콘: `python3 scripts/icons/make_app_icon.py`(Pillow 필요)로 `sprite.json`의 `idle` 첫 칸에서 1024px 원본(`src-tauri/icons/app-icon.png`)을 만들고,
  `npm run tauri icon src-tauri/icons/app-icon.png`로 플랫폼별 아이콘을 만든다. 함께 생기는 `icons/android`, `icons/ios`는 데스크톱 전용이라 지운다.
  트레이 아이콘도 같은 그림이다(`default_window_icon`). 템플릿의 `npm run chicon`(genicns.js)은 `sharp`, `png-to-ico`가 설치돼 있지 않아 동작하지 않는다.
- 이 맥에서 `python3`이 가상환경 파이썬을 먼저 찾으면 Pillow가 없다. `~/.pyenv/shims/python3`에는 있다.

## 사용자와 정한 원칙

- Windows도 함께 생각하고 개발한다. 회사(Windows 10/11)에서도 쓸 앱이다(2026-11-01). macOS 전용 기능을 넣을 때 Windows에서 어떻게 할지(또는 필요 없는 이유)를 같이 정하고,
  `cargo check --target x86_64-pc-windows-gnu --all-targets`로 Windows 컴파일을 확인한다(이 맥에 타깃이 설치돼 있다. 링크는 안 돼서 실행과 테스트는 Windows에서 한다).
  회사 PC NAC 때문에 설치나 로그 쓰기가 막히면 그때 조치한다(사용자 결정, 2026-11-01).
- 나중에 펫에 Claude를 넣을 구상이 있다(아직 구상 단계). 펫 행동을 밖에서 시킬 수 있는 구조를 막지 않는다.
- 그림은 사용자가 만든다. 코드로 자세를 새로 그리거나 그림을 고쳐 그리지 않는다.
  처음에 코드로 만든 엎드리기·잠자기 그림은 사용자 판단으로 모두 되돌렸다.
  정리는 기계적인 작업만 한다: 색 맞추기, 배경 잔여물 지우기, 정수 픽셀 단위 이동, 여백 자르기.
- `assets/sprites/`의 원본은 고치지도, 옮기지도, 정리하지도 않는다. zip, 중복 파일(sniff), `.DS_Store`도 일부러 둔 것이다.
- 용량을 줄일 때도 무손실만 쓴다. 손실 압축(pngquant 등)은 그림이 상해서 쓰지 않았다.
- `public/`의 파일은 전부 빌드에 들어간다. 앱이 읽지 않는 파일은 `public/` 밖에 둔다.
- 작업을 마치면 관련 문서(이 문서, `README.md`, `docs/sprite-contract.md`)를 함께 고친다.

## 코드 스타일과 함정

- Rust는 제어문(if, match, for 등)의 여는 중괄호를 다음 줄에 쓰고, 줄 길이를 자르지 않는다.
  rustfmt 설정이 없고, 안정판 rustfmt로는 이 모양을 만들 수 없다.
  에디터의 저장 시 자동 포맷이 켜져 있으면 파일 전체가 rustfmt 기본 모양으로 바뀐다. Rust 파일은 자동 포맷 없이 고친다.
- 주석과 문서는 한국어, 커밋 메시지는 영어 conventional commits(`feat:`, `fix:`, `refactor:`, `docs:`, `chore:`, `perf:`).
- Rust 테스트는 각 파일 안의 `mod tests`에 둔다.
- TS는 `lib: ES2020`이라 `Object.hasOwn`, `Array.prototype.at` 같은 API를 쓰지 않는다.
- vitest 환경(happy-dom)에서는 `import.meta.url`이 파일 URL이 아니다. 테스트에서 파일을 읽을 때는 `__dirname`을 기준으로 한다.
- 프로젝트는 외장 디스크(`/Volumes/Storage-01`)에 있다. 작업 중 디스크가 분리된 적이 있으니, "Device not configured" 같은 오류가 나면 마운트부터 확인한다.
- docker 컨테이너 빌드(`scripts/lib/docker.mjs`)는 프로젝트 전체를 tar로 보내서 `assets/`(약 39MB)도 함께 넘어간다. 결과물에는 영향이 없다.
- 빌드 이미지(`docker/Dockerfile`, Debian bookworm)의 NSIS는 3.08인데 Tauri CLI 2.12의 설치 파일 템플릿은 3.09부터 있는 `Win\RestartManager.nsh`를 쓴다.
  그 헤더만 NSIS 3.11 소스에서 받아 해시를 확인하고 넣는다. 템플릿 저장소(tauri-mantine-template)의 Dockerfile에는 아직 이 수정이 없다.

## 자세와 행동을 늘릴 때

새 자세를 추가할 때 고칠 곳. 이름은 모두 같아야 한다.

1. `src-tauri/src/habitat/model/dto.rs`의 `Pose`
2. `src-tauri/src/habitat/service/snapshot_service.rs`의 행동 → 자세 변환
3. `src/types/overlay.ts`의 `PetPose`
4. `src/lib/overlay/spriteManifest.ts`의 필수 자세 목록, 또는 선택 자세와 그림이 없을 때 대신 쓸 자세
5. `src/lib/overlay/fallbackRenderer.ts`의 `POSE_STRETCH`
6. `public/sprites/sprite.json`과 `docs/sprite-contract.md`

새 행동은 `src-tauri/src/pet/model/pet.rs`의 `Behavior`에 추가한다. 언제 시작하고 끝나는지는 `behavior_service.rs`,
움직임은 `physics_service.rs`, 수치는 `SimConfig`에 둔다. `SimConfig`에 필드를 더하면 설정 창 목록(`settings/service/sim_fields.rs`)에도 더한다.
빠뜨리면 그 파일의 테스트 `every_sim_config_field_is_listed`가 컴파일되지 않는다. 그림 길이에 맞춘 값은 `.locked()`로 잠근다. 커서에 반응하는 행동은 `colony_service.rs`의 `update_petting`(쓰다듬기, 몸짓 판정은 `stroke_service.rs`)과 `update_curiosity`(킁킁)를 참고한다.
펫끼리 하는 행동은 `social_service.rs`의 `SocialState`가 상대 ID로 관리한다. `Behavior`와 스냅샷 자세는 기존 것을 재사용한다.
공동 행동 중인 개체는 `MovementContext::managed`로 무작위 행동·발판 이동을 잠시 막고, 따라가기와 낮잠 접근은 `target_x`에서 멈춘다.
낮잠에 초대하는 개체는 평소대로 쉬는 시간을 소모한다. 상대가 먼저 깨면 접근을 취소하고, 합류 후에는 각자 평소대로 잔다.
잡기·클릭·쓰다듬기·커서 킁킁 반응은 먼저 공동 행동을 해제한다. 잡으면 그리는 순서가 바뀌므로 인덱스를 상대 식별자로 쓰지 않는다.
이동할 때 `spacing_service`가 앞선 개체의 이번 틱 위치까지 반영해 몸 앞에서 멈추게 한다. 눕는 순간의 폭과 착지 공간도 같은 기준으로 검사한다.
끝날 때 마무리 동작이 필요한 행동은 `Outro`에 종류를 더하고, `behavior_service.rs`의 `outro_of`, `SimConfig::outro_seconds`,
`snapshot_service.rs`의 `behavior_pose`(outro 플래그), `sprite.json`의 `outro` 칸을 함께 고친다.

## 토끼 그림

- 생성기 시트: 4096×2048, 512px 칸 8×4 = 32칸, 8fps. zip 안 `manifest.json`에 fps가 있다.
- 생성기의 버릇 (정리 스크립트가 고친다)
  - 0번 칸은 모든 시트에 공통인 서 있는 자세이고 순백이다. 1~31번은 분홍빛이 돈다 → 0번 색에 맞춘다.
  - 크로마키 초록이 귀·다리·꼬리 사이에 남는다 → 지운다. sleep의 zzz(연한 초록)는 일부러 남긴다.
  - 발이 바닥 아래로 파묻히거나(데굴 최대 25px) 뜬다 → 발 기준선에 맞춘다.
  - 점프가 칸 안에서 뒤로 114px 밀린다 → 제자리로 옮긴다.
- 정리 결과는 `public/sprites/rabit/`에 같은 폴더 구조로 생긴다. 함께 생기는 `sheets.json`에 시트마다 칸 크기·발 위치(anchor)·fps가,
  칸마다 옮긴 거리(dx, dy)·상태(ground/air/held)·발 기준선에서 뜬 높이(lift)가 적힌다.
- 시트를 앱에 쓰려면 `sprite.json`의 `sheets`에 url과 칸 크기·발 위치를 `sheets.json`에서 그대로 옮겨 적는다.
  `npm test`가 적은 칸 크기와 실제 PNG 크기가 맞는지 검사한다. 공중 칸을 쓸 때는 `anchorY`를 (시트의 anchorY − 그 칸의 lift)로 적는다.
- 그림은 왼쪽을 본다(`facing: "left"`). 서 있는 몸 가로폭(꼬리 포함)은 162px라 80pt로 그리면 레티나에서 거의 1:1이다.
- 걷기 속도는 그림에 맞췄다. `stepRatio` 0.048(한 칸에 디딘 발이 약 7.8px 밀림) × 한 주기 17칸 = `walk_stride_ratio` 0.816,
  17칸 / 8fps = `walk_cycle_seconds` 2.125 → 약 31pt/s. 걷기 그림을 바꾸면 세 값을 함께 다시 잰다.
- 달리기(질주) 속도도 그림에 맞췄다. 깡충 뛰는 걸음이라 한 발이 두 칸 연속 바닥에 닿지 않아 걷기처럼 디딘 발을 따라갈 수 없다.
  대신 앞발이 닿은 칸 바로 다음 칸에 뒷발이 닿을 때 둘의 x 거리를 쟀다(10쌍 평균 약 73px). 뒷발이 앞발 자리에 내려앉는다고 보면
  바닥이 한 칸에 73px 흐르는 것이라 `stepRatio` 0.45(73 / 162) × 한 주기 16칸 = `run_stride_ratio` 7.2,
  16칸 / 8fps = `run_cycle_seconds` 2.0 → 약 288pt/s(걷기의 약 9배). 측정 도구는 저장소에 두지 않았다.
  공중 칸은 칸 안에 뜬 높이가 그려져 있어 시트의 발 위치 그대로 그리면 깡충거린다. 테스트의 `STRIDES`가 이 값을 함께 검사한다.
- 잔동작(`look`, `sniff`, `groom`)의 길이도 그림에 맞췄다. 32칸 / 8fps = `fidget_seconds` 4.0.
  시뮬레이션이 이 시간 동안 잔동작을 유지해야 그림이 서 있는 자세로 돌아온 뒤 다음 행동으로 넘어간다.
  잔동작 그림의 칸 수나 fps를 바꾸면 `fidget_seconds`와 `spriteManifest.test.ts`의 `FIDGET_SECONDS`를 함께 고친다(테스트가 어긋남을 잡는다).
- 마무리 동작(outro)의 길이도 그림에 맞췄다. 칸 수 / 8fps = `petted_outro_seconds` 0.5(4칸), `doze_outro_seconds` 1.5(12칸),
  `sleep_outro_seconds` 2.0(16칸), `roll_outro_seconds` 0.75(6칸). outro 칸을 바꾸면 이 값과 테스트의 `OUTRO_SECONDS`를 함께 고친다.
- 뛰어오르기는 웅크리기(`crouch` 6칸 = `crouch_seconds` 0.75) → 솟아오르기(`jump`) → 내려오기(`fall`) → 착지(`land` 6칸 = `land_seconds` 0.75)이다.
  공중 칸은 칸마다 뜬 높이가 44~67px로 달라서, 높이가 거의 같은 11~15번(62~67px, 평균 65.44)만 `jump`에 쓰고
  `anchorY`를 249.38(314.82 − 65.44)로 적었다. 도약 칸 8번(44px)을 같이 쓰면 그 칸에서 발이 발판 아래로 10pt쯤 파묻힌다.
- 찔림 점프(`poked`)는 2~27번 26칸 / 8fps = `poked_seconds` 3.25. 공중 칸(19~24)은 칸 안에 뜬 높이가 그려져 있어,
  발 위치를 바닥에 둔 채 그리면 제자리에서 뛰어오른다. 칸을 바꾸면 테스트의 `POKED_SECONDS`도 고친다.
- 일어나는 그림은 시트에 없다. 앉거나 눕는 칸을 거꾸로 재생해 일어나게 했다(칸 순서만 바꾸고 그림은 그대로다).
  졸기는 화들짝 깨는 칸(18~24) 뒤에 앉는 칸을 거꾸로(4~0) 붙였다. 24의 귀를 세운 앉은 자세가 4와 가장 가깝다.

### 시트별 내용

칸 번호는 눈으로 본 대략값이다. 원본과 정리본의 칸 번호는 같다.

| 시트 | 내용 | 끝 자세 | 지금 쓰는 곳 |
|---|---|---|---|
| `idle/idle-ear-twitch` | 4~27 눈 감고 귀를 쫑긋거리다 접었다 폄 | 서기 | `idle` 0~31 반복 |
| `idle/idle-look-around` | 3~13 위·뒤를 봄, 14~17 정면, 18~25 반대쪽 | 서기 | `look` 0~31 한 번 |
| `idle/sniff-idle-motion` | 2~25 코를 들고 킁킁(16~23 눈 감음) | 서기 | `sniff` 0~31 한 번(쉬는 중, 커서가 가까이 올 때) |
| `idle/ear-clean-idle` | 4~27 귀를 내려 앞발로 닦음 | 서기 | `groom` 0~31 한 번 |
| `idle/happy-petting-reaction` | 1~5 눈 감기, 6~23 행복(11~14 반짝이), 26~31 눈 뜨기 | 서기 | `petted` 1~5 뒤 6~23 반복, 끝날 때 26~29 |
| `idle/sitting-doze-idle` | 0~7 앉기, 8~17 졸기(13~17 꾸벅), 18~24 화들짝 깨서 앉아 있음, 25~31 다시 졺 | 앉아서 졺 | `doze` 0~12 뒤 13~17 왕복 ×6 + 18~31 반복, 끝날 때 18~24 + 4~0 |
| `idle/sleep-prone-anim` | 0~15 웅크려 엎드림, 16~31 잠(zzz가 없다가 차오름) | 엎드려 잠 | `sleep` 0~15 뒤 16~31 반복, 끝날 때 15~0 거꾸로 |
| `idle/ground-roll-over` | 0~3 서기, 4 눕기, 5~19 배를 보이고 누워 버둥, 20~25 데굴, 26~31 다시 누움 | 누움 | `roll` 0~7 뒤 8~31 반복, 끝날 때 5~0 거꾸로 |
| `interact/drag-and-drop` | 2~6 들림, 7~17 버둥, 18~21 내려옴, 22~27 착지, 28~31 서기 | 서기 | `held` 7~14 반복 |
| `interact/sniff-idle-motion` | `idle/`의 sniff와 같은 파일 | 서기 | - |
| `jump/poke-jump-reaction` | 2~4 찔림, 5~8 놀람 표시, 9~18 웅크림, 19~24 점프(공중), 25~26 착지, 27~31 서기 | 서기 | `poked` 2~27 한 번(클릭) |
| `jump/locomotion-jump-cycle` | 2~7 웅크림, 8 도약, 9~15 공중(다리 모음), 16~17 내려옴, 18~21 착지하며 움츠림, 22~23 일어섬 | 서기 | `crouch` 2~6 뒤 7 유지, `jump` 11~14 뒤 15 유지, `fall` 17, `land` 18~22 뒤 23 유지 |
| `run/locomotion-calm-walk` | 제자리 걷기, 10~26이 한 주기 | 서기 | `walk` 17번부터 10~26 반복 |
| `run/locomotion-fast-sprint` | 제자리 깡충 질주, 1~16이 한 주기, 공중 칸 있음 | 서기 | `run` 2~16, 1 반복(이동 거리로 넘김) |

`drag-and-drop`의 버둥 칸 일부에 발밑 흐릿한 분홍 자국이 있는데, 원본 그림에 있던 것이다.

## 시뮬레이션 수치 (`SimConfig` 기본값)

| 값 | 의미 |
|---|---|
| `body_size` 80 | 몸 가로폭(pt). 잡을 수 있는 영역은 발에서 위로 80pt인 정사각형이다(귀는 밖) |
| `walk_stride_ratio` 0.816, `walk_cycle_seconds` 2.125 | 걷기 약 31pt/s. 위 "걷기 속도" 참고 |
| `idle_time` 1.5~5초, `walk_time` 2~6초 | 행동 길이 |
| `walk_chance` 0.6, `turn_chance` 0.5 | 다음 행동 고르기 |
| `run_chance` 0.15, `run_time` 1.5~3초, `run_stride_ratio` 7.2, `run_cycle_seconds` 2.0 | 걷기 대신 달릴 확률, 달리는 시간, 약 288pt/s |
| `lounge_chance` 0.2, `lounge_time` 8~20초 | 걷지 않기로 했을 때 앉거나 누워 쉴(졸기, 잠, 뒹굴기) 확률, 그 길이(일어나는 시간 제외) |
| `fidget_chance` 0.5, `fidget_seconds` 4.0 | 걷지도 오래 쉬지도 않기로 했을 때 잔동작을 할 확률(나머지는 그냥 서기), 잔동작 한 번의 길이 |
| `*_outro_seconds` | 마무리 동작(눈 뜨기, 일어나기)의 길이. 위 "토끼 그림" 참고 |
| `edge_drop_chance` 0.35 | 발판 끝에서 뛰어내릴 확률 |
| `jump_chance` 0.3, `jump_min_rise` 20, `jump_max_rise` 180, `jump_reach` 160, `jump_clearance` 24 | 새 행동을 고를 때 닿을 만한 더 높은 발판이 있으면 뛰어오를 확률, 높이 범위, 가로 거리, 착지점보다 더 솟는 높이 |
| `jump_ahead_chance` 0.5 | 걷다가 더 높은 발판 아래로 들어서려 할 때 그 위로 뛰어오를 확률 |
| `crouch_seconds` 0.75, `land_seconds` 0.75 | 웅크리기, 착지 동작 길이 |
| `head_area` 앞 0.5, 뒤 0.25, 위 0.45~1.5 | 머리(귀 포함) 영역. 발 위치 기준, 몸 가로폭 대비 |
| `stroke_min_travel` 6, `stroke_turns` 2, `stroke_pause` 0.4 | 쓰다듬기: 한 번 쓸어야 하는 거리, 방향을 바꿔야 하는 횟수, 이보다 오래 멈추면 처음부터 |
| `petting_linger` 0.8 | 쓰다듬기를 그만둔 뒤 여운 |
| `cursor_patience` 3 | 커서가 이만큼 움직이지 않으면 사람이 쓰고 있지 않은 것으로 보고 킁킁 반응을 하지 않는다 |
| `sniff_distance` 110, `sniff_cooldown` 20 | 커서가 몸 중심에서 이 거리 안으로 오면(몸 위 포함) 킁킁, 한 번 반응한 뒤 다시 반응하기까지 |
| `poked_seconds` 3.25 | 찔림 점프 길이 |
| `social.notice_ratio` 4, `greeting_ratio` 1.3, `release_ratio` 6 | 이웃 인식 320pt, 코 인사 104pt, 놀이를 끝내는 거리 480pt(몸폭 80pt 기준). 같은 발판의 같은 연속 구간만 대상 |
| `social.gap_ratio` 0.1, `lounge_width_ratio` 1.5 | 몸 사이 여유 8pt. 서 있는 둘의 중심 간격은 최소 88pt, 앉거나 누운 둘은 128pt |
| `social.follow_gap_ratio` 1.5, `nap_gap_ratio` 1.65 | 따라가기 간격 120pt, 낮잠 합류 간격 132pt. 누울 공간이 없으면 합류하지 않는다 |
| `social.attempt_interval` 2, `cooldown` 20 | 놀이·낮잠·뛰어넘기 시도 간격(초), 공동 행동 종료·입력 중단 뒤 다시 참여하기까지의 대기(초). 코 인사와 충돌 회피는 매 틱 확인 |
| `social.play_chance` 0.3, `chase_chance` 0.5, `nap_chance` 0.6 | 시도할 때 놀이를 시작할 확률, 놀이 중 술래잡기를 고를 확률, 자거나 조는 상대 옆에 합류할 확률 |
| `social.play_time` 4~8초, `tag_seconds` 2 | 놀이 길이, 술래 교대 간격. 발판 끝에 닿기 전에도 술래를 바꿔 반대로 달린다 |
| `social.hop_chance` 0.25, `hop_min_ratio` 2.2, `hop_trigger_ratio` 2.5, `hop_height_ratio` 2.5 | 다가가는 상대와 176~200pt 떨어져 있으면 가끔 뛰어넘기를 준비한다. 상대 너머 200pt에 착지하고 200pt 높이로 뛴다. 위쪽 발판이나 세 번째 개체가 경로를 막으면 뛰지 않는다 |
| `HabitatConfig`의 `click_distance` 4, `click_time` 0.25초 | 펫을 누른 뒤 커서가 이보다 움직이거나 오래 누르면 잡기, 그 전에 떼면 클릭(찔림) |

## 결정 기록

- 설정 창(사용자 선택, 2026-11-04): 트레이의 "설정"으로 연다. 기본 탭에는 시작 설정(로그인할 때 자동 실행, 처음 데려올 펫 수)만 두고,
  고급 탭에서 `SimConfig` 수치 전체를 묶음별로 고친다. 바꾸면 바로 적용하고 저장해 다시 켜도 유지한다.
  그림 길이에 맞춘 값(걸음·달리기 폭과 주기, 웅크리기·착지·잔동작·마무리 동작·찔림 시간)은 보여만 주고 잠근다.
  설정 파일(앱 설정 폴더의 `settings.json`)에는 기본값과 다른 값만 키별로 저장한다. 코드의 기본값을 바꾸면 사용자가 고치지 않은 값에는 그대로 반영된다.
  자동 실행 상태는 OS(macOS LaunchAgent, Windows 레지스트리 Run 키)에 있어 파일에 저장하지 않는다.
- 펫끼리 상호작용은 거리와 발판 조건으로 범위를 정한다(사용자 합의, 2026-11-02).
  같은 발판의 끊기지 않은 구간에서 자동으로 발생하고, 따로 켜고 끄는 메뉴는 두지 않는다.
  (2026-11-04부터 거리와 확률은 설정 창 고급 탭의 "펫끼리"에서 고칠 수 있다. 확률을 0으로 두면 사실상 끈다.)
  다른 창까지 찾아가는 경로 탐색은 포함하지 않는다. 마우스 반응과 충돌 회피가 우선이고, 뛰어넘기는 경로와 착지 공간을 확보할 때만 한다.
- 강아지에서 토끼로 바꿨다. 강아지 그림 파일은 아직 `public/sprites/`에 남아 있다(다음 할 일 참고).
- 강아지 두 종(누렁이, 말티즈)을 다시 들이기로 했다(2026-11-08). 시트는 생성 사이트(spriteflow.io) 대신 사용자가 ComfyUI로 직접 만들고,
  동작당 32칸(512px 칸 8×4), 생성 기준 16fps(2초 분량)이고 앱 재생 속도는 동작별로 정한다.
  제자리 동작은 Wan2.2로 한 번에, 자세가 크게 바뀌는 동작은 키포즈를 먼저 승인받고 사이를 채운다(혼합 방식).
  동작 목록과 칸 구성은 `docs/puppy-sprite-plan.md`에 있다.
- 앱 아이콘은 템플릿의 Tauri 로고 대신 토끼 서 있는 자세(idle 0번)를 쓴다(사용자 선택, 2026-11-01). 그림은 고치지 않고 자르기·여백·크기 조절만 했다.
  토끼가 원래 약 166x239px라 1024px 원본은 3.76배 늘린 것이어서, 아주 큰 크기에서는 조금 흐리다. 배경은 투명이고 트레이 아이콘도 같은 컬러 그림이다.
- 걷기 속도를 그림에 맞춰 128pt/s에서 약 31pt/s로 낮췄다(사용자 선택). 빠른 이동은 질주 시트로 넣었고, 같은 원칙으로 속도를 그림에 맞췄다(약 288pt/s).
  처음에는 0.6~1.6초만 달렸는데, 앱에서 본 사용자가 너무 짧다고 해서 1.5~3초로 늘렸다(2026-11-01). 느리게 하려면 `run_cycle_seconds`를 늘리면 된다(그림이 그만큼 느리게 재생되고 발은 미끄러지지 않는다).
- 번식 기능을 지웠다(사용자 요청). 새끼와 성장도 번식으로만 생겨서 함께 지웠다. 털색과 무늬는 대체 그림이 쓰므로 남겼다.
- 쓰다듬기는 커서가 머리(귀 포함) 위를 왔다 갔다 할 때만 된다(사용자 제안, 2026-11-01). 처음에는 커서를 몸 위에 0.3초 올려 두면 됐다.
  한 방향으로 6pt 넘게 움직였다가 방향을 바꾸는 것을 가로나 세로로 두 번 하면 쓰다듬기이고, 0.4초 넘게 멈추거나 머리를 벗어나면 처음부터 다시 센다
  (`stroke_service.rs`의 `StrokeTracker`). 버튼을 누르고 있거나 펫이 공중에 있으면 아니다.
  머리 영역(`head_area`)은 서 있는 그림에서 잰 비율이라 앉거나 누운 자세에서는 실제 머리와 조금 어긋난다.
- 커서를 올려 두거나 가까이 대는 것은 킁킁 반응이다(몸 위 포함). 앉거나 누운 펫은 올려 두기만 해서는 깨지 않고, 쓰다듬어야 일어난다.
- 자세가 바뀌면 애니메이션을 처음 칸부터 재생한다. 시트가 모두 서 있는 자세로 시작하기 때문이다.
- 쉬는 동안의 변화는 Rust 행동(`Behavior::Fidget`)으로 넣었다. 프런트엔드가 무작위로 고르면 모니터 경계에 걸친 펫이
  양쪽 오버레이에서 다른 동작을 하고, 대기 시간이 그림 길이와 무관하게 끝나 동작이 중간에 잘린다.
  잔동작은 그림 길이만큼 끊지 않고 이어가며, 쓰다듬기·잡기·발판이 사라져 떨어질 때만 끊긴다. 착지 직후에는 그냥 선다.
- 앉거나 누운 채 끝나는 동작(졸기, 잠, 뒹굴기)과 쓰다듬기는 끝날 때 마무리 동작(`Behavior::Outro`)을 거친다.
  Rust가 그 시간만큼 펫을 제자리에 두고 스냅샷의 `outro`를 켜면, 오버레이가 `sprite.json`의 outro 칸을 한 번 재생한다.
  자세 이름을 따로 두지 않고 플래그로 한 것은, 자세마다 "끝내는 중" 자세를 하나씩 늘리지 않기 위해서다.
- 마무리 동작이 끝나면 바로 다음 행동을 고르지 않고 잠깐 선다(`rest`). 커서를 올려 둔 채 일어난 펫이 곧바로 다시 앉았다가 깨거나,
  한 틱 동안 걷기 그림이 끼어드는 것을 막는다.
- 앉거나 누운 펫을 쓰다듬으면 먼저 일어나고, 일어나는 동안 커서는 무시하며, 다 일어난 뒤 커서가 남아 있으면 쓰다듬어진다.
  잡으면 바로 들린다(일어나는 동작 없음).
- 펫을 눌러도 바로 들지 않는다. 커서가 4pt 넘게 움직이거나 0.25초 넘게 누르고 있으면 그때 잡고, 그 전에 떼면 클릭으로 보고 놀라 뛴다.
  누른 채 대기하는 동안에도 오버레이는 입력을 받는다. 앉거나 누운 펫을 클릭하면 놀라는 대신 일어난다.
- 펫을 오른쪽 클릭해도 웹뷰 기본 메뉴(새로고침, 요소 검사 등)가 뜨지 않게 오버레이에서 `contextmenu` 기본 동작을 막는다(`Overlay.tsx`의 `blockDefaultMenu`).
  오른쪽 클릭 자체는 막지 않으므로, 펫 전용 메뉴(예: 먹이 주기)를 만들면 그 처리에서 띄운다. 설정 창과 로그 뷰어의 기본 메뉴는 그대로다.
- 더 높은 발판으로 뛰어오르는 때는 두 가지다. 새 행동을 고르는 순간(`jump_chance` 0.3)과, 걷거나 달리다가 더 높은 발판 구간 아래로
  들어서려는 순간(`jump_ahead_chance` 0.5, 나머지는 그 뒤로 지나간다)이다. 뒤의 것은 사용자가 Dock 뒤를 태연히 걷는 것을 보고 넣었다.
  창은 옆에 있는 것만 대상이다(지금 x가 그 발판 구간 밖). 바로 위의 창으로 뛰면 창 앞면을 뚫고 오르는 것처럼 보이기 때문이다.
  Dock은 오버레이보다 높은 층에 그려져 펫이 그 뒤에 가려지므로, Dock 뒤에서 바로 위로 솟아오르는 것도 허용한다.
  착지점은 구간 끝에서 몸 절반만큼 안쪽(Dock 뒤에서는 제자리 위)이고, 착지점보다 24pt 높이 솟는 포물선으로 뛴다.
  웅크리는 동안 창이 움직여도 정해 둔 속도로 뛴다(빗나가면 그냥 떨어진다).
- 펫 때문에 쓰던 창의 포커스를 빼앗지 않는다(사용자 보고).
  - 실행할 때: 앱을 활성화하지 않는다(`activate_ignoring_other_apps(false)`). tao는 기본으로 실행 직후 앱을 활성화해서,
    `npm run tauri dev`가 다시 빌드해 재시작할 때마다 쓰던 창의 포커스를 가져갔다.
  - 펫을 누를 때(macOS): 오버레이 창은 키 창이 될 수 없지만(`focusable(false)`), 비활성 앱의 창을 누르면 macOS가 앱을 활성화해 키보드 포커스가 사라졌다.
    오버레이를 만든 뒤 비공개 메서드 `_setPreventsActivation:`(비활성화 패널이 쓰는 것)을 부른다(`overlay_window.rs`).
    tauri-nspanel처럼 창 클래스를 NSPanel로 바꿔치기하는 방법은 tao 내부 상태를 건드려 쓰지 않았다. 메서드가 없는 macOS에서는 경고만 남긴다.
  - Windows: tao가 `focusable(false)`인 창에 `WS_EX_NOACTIVATE`를 붙이고 `focused(false)`면 활성화하지 않고 띄워서 따로 할 일이 없다(회사 PC에서 문제 보고 없음, 2026-11-03).
- Windows 좌표: Win32는 물리 px를 준다. 시뮬레이션 좌표는 모니터마다 "물리 위치 ÷ 그 모니터 배율"이므로(`monitor_source.rs`),
  창 테두리와 커서도 그 점이 속한 모니터의 배율로 나눈다(`world/model/dto.rs`의 `physical_to_logical`, `physical_rect_to_logical`).
  창은 윗변 가운데가 속한 모니터 배율을 쓴다. 배율이 다른 모니터가 붙어 있으면 이 좌표계에서 모니터 사이가 벌어지거나 겹친다(같은 배율이면 문제없다).
  오버레이 창은 논리 위치로 놓으면 배율이 다른 보조 모니터에서 어긋날 수 있어, 만든 뒤 물리 위치·크기로 다시 놓는다.
  그 뒤에도 창이 옮겨지거나 크기가 바뀌면(`Moved`, `Resized`) 모니터의 물리 영역과 비교해 다르면 다시 맞추고 `오버레이 … 다시 맞춘다` 경고를 남긴다.
  배율이 바뀔 때 tao는 `ScaleFactorChanged`를 보낸 뒤에 Windows가 제안한 영역으로 창을 놓으므로, 그 이벤트에서 맞추면 덮어써진다(예전 구현이 그랬다).
  다시 맞춰도 목표에 닿지 않으면 그 영역에 있는 동안은 다시 시도하지 않는다(OS와 서로 되돌리기 방지).
- Windows 창 목록에서 빼는 것: 보이지 않거나 최소화된 창, 자기 프로세스, 도구 창(`WS_EX_TOOLWINDOW`), 클릭이 통과하는 창(`WS_EX_TRANSPARENT`, 다른 앱의 오버레이),
  다른 가상 데스크톱이나 시스템이 숨긴 창(`DWMWA_CLOAKED`), 바탕화면(`Progman`, `WorkerW`)과 작업 표시줄. 테두리는 그림자를 뺀 `DWMWA_EXTENDED_FRAME_BOUNDS`다.
  작업 표시줄은 작업 영역 밖이라 바닥(작업 영역 아랫변)이 곧 작업 표시줄 윗변이고, Dock 같은 별도 발판은 없다.
- Windows 커서: `GetCursorPos`와 `GetAsyncKeyState`. `GetAsyncKeyState`는 물리 버튼을 보므로 마우스 좌우를 바꾼 설정(`SM_SWAPBUTTON`)이면 오른쪽 버튼을 본다.
- 모든 착지(뛰어내리기, 놓기, 처음 떨어지기 포함)에 착지 동작(`land`)을 넣었다. 끝나면 마무리 동작처럼 잠깐 선다.
- 공중 자세는 솟는 중(`jump`)과 내려오는 중(`fall`)으로 나눴다. 모서리에서 뛰어내릴 때도 잠깐 `jump`가 보인다.
- 커서가 가까이 오면 그냥 서 있거나 걷던 펫만 커서 쪽으로 돌아 킁킁거린다(다른 동작 중이면 무시). 쉬는 중의 킁킁과 같은 행동
  (`Fidget::Sniff`)이다. 한 번 반응하면 20초 동안은 다시 반응하지 않아서 커서를 쫓아다니며 계속 킁킁거리지는 않는다.

## 현재 상태

- v0.2.0 배포 완료(2026-11-02): 소스 커밋 `9a1becf`를 먼저 푸시하고 그 커밋에서 macOS Apple Silicon DMG와 Windows x64 NSIS 설치 파일을 빌드했다.
  [Gitea 릴리스](https://git.gwondori.org/Public/Pawse/releases/tag/v0.2.0)에 설치 파일 2개와 `.sha256` 2개, `docs/release-notes/v0.2.0.md`의 본문을 올렸다.
  두 설치 파일의 SHA-256, DMG 무결성, macOS 앱 내부 버전 0.2.0, 원격 태그의 소스 커밋을 확인했고, 업로드한 파일 4개를 다시 내려받아 로컬과 해시가 같은지 확인했다.
  `.gitea_token`은 Git과 컨테이너 소스 전송에서 제외한다.
  2026-11-03~04에 Windows 실기 확인을 반영해 v0.1.0, v0.2.0 릴리스 노트의 Windows 문장을 고치고, Gitea 릴리스 본문도 API(PATCH)로 같은 내용으로 바꿨다.
  `release.mjs`는 기존 릴리스 본문을 덮어쓰지 않으므로 본문만 고칠 때는 API를 직접 쓴다. 설치 파일은 건드리지 않았다.
  Gitea의 v0.1.0 본문은 사용자가 직접 올린 것이라 저장소 파일과 달리 제목 줄이 없고 줄 끝이 CRLF다. 고칠 때 그 형식을 유지한다.
- **macOS dmg 서명 문제(2026-11-10 발견)**: v0.1.0, v0.2.0 dmg의 앱은 링커가 실행 파일에만 붙인 서명뿐이고 앱 묶음은 서명되지 않았다
  (`codesign --verify`: "code has no resources but signature indicates they must be present").
  다른 맥에서 내려받으면 "손상됨, 휴지통으로 이동"만 뜨고 "그래도 열기"도 나오지 않는다(사용자가 겪음). 빌드한 맥에서는 격리 표시가 없어 몰랐다.
  두 릴리스 노트와 Gitea 본문(API PATCH, v0.1.0은 CRLF 유지)의 macOS 안내를 `/usr/bin/xattr -dr com.apple.quarantine /Applications/pawse.app`로 바꿨다.
  `xattr`는 전체 경로로 쓴다. 이 맥처럼 pyenv·Homebrew의 파이썬 `xattr`가 PATH 앞에 있으면 `-r`이 없다. 설치 파일은 바꾸지 않았다.
  고친 것: `tauri.conf.json`에 `bundle.macOS.signingIdentity: "-"`(앱 묶음 전체 임시 서명), `scripts/lib/macos.mjs`(인증서 고르기, dmg 서명·공증, dmg 검사),
  `release.mjs`가 dmg마다 검사하고 깨졌으면 멈춤, tauri의 `xattr -crs`가 시스템 xattr을 쓰도록 빌드 중에만 PATH 앞에 둠, 옵션 `--notary-profile`.
  HEAD로 시험 빌드해서 서명 검사 통과(`flags=adhoc,runtime`, Info.plist·리소스 봉인)와 기존 0.2.0 dmg에서 검사가 멈추는 것을 확인했다.
  시험 빌드는 0.2.0 이름이라 치우고 원래 0.2.0 파일(`release/`, `bundle/`)을 해시까지 같게 되돌렸다. 새 서명 앱을 실제로 띄워 보지는 않았다.
  이 맥의 키체인에는 `Apple Development` 인증서만 있고 `Developer ID Application`과 공증 프로필은 아직 없다.
- 되는 것: 서기, 걷기, 짧게 달리기, 쉬는 동안의 잔동작(둘러보기, 킁킁, 귀 닦기), 앉거나 누워 쉬기(졸기, 잠, 뒹굴기)와 일어나기,
  발판 끝에서 뛰어내리기와 돌아서기, 더 높은 발판(Dock, 옆 창)으로 뛰어오르기, 떨어지기와 착지, 들어 옮기기,
  머리를 왔다 갔다 쓰다듬기와 끝날 때 눈 뜨기, 클릭하면 놀라 뛰기, 커서를 올려 두거나 가까이 대면 킁킁거리기,
  트레이 메뉴(토끼 데려오기, 발판 표시, 설정, 로그 뷰어, 종료).
- 설정 창(2026-11-04): 기본 탭(로그인할 때 자동 실행, 처음 데려올 펫 수)과 고급 탭(`SimConfig` 68개 값, 잠긴 값 12개)을 만들었다.
  입력을 멈추고 0.4초 뒤(칸을 벗어나면 바로) 값을 보내고, Rust가 범위·정수·잠금·최소≤최대 짝을 검사한 뒤 무리에 적용하고 저장한다.
  설정 파일은 실행할 때 읽고, 쓸 수 없는 값은 경고를 남기고 기본값을 쓴다. 로그에 `설정 파일: <경로>`가 남는다.
  `npm run tauri dev`로 다시 시작했을 때 설정 파일을 읽고 정상 시작하는 것까지 확인했다. 창 화면은 아직 눈으로 보지 못했다
  (트레이 메뉴가 macOS 손쉬운 사용 API로 열리지 않아 자동으로 띄우지 못했다).
- 플랫폼: macOS와 Windows에서 쓰는 중이다. Windows는 사용자가 회사 PC에서 돌려 보고 잘 된다고 확인했다(2026-11-03).
  2026-11-05: 오래 켜 두면 Windows에서 펫이 8px 떠 보이던 문제를 고쳤다(오버레이 창이 모니터 영역에서 벗어나면 다시 맞춘다. "다음 할 일" 4 참고).
  회사 PC에서 개발 실행으로 창을 (-8,-8) 2576x1456, 위치만, 크기만 어긋나게 옮겨 보고 매번 한 번에 제자리로 돌아오는 것과 펫 발이 작업 표시줄 윗변에 붙는 것을 확인했다.
  설치본(v0.2.0)에는 아직 없다.
  2026-11-05: 펫을 오른쪽 클릭하면 뜨던 웹뷰 기본 메뉴를 막았다(위 "결정 기록"). 타입 검사와 프런트엔드 테스트만 돌렸고 실제 앱에서는 아직 보지 못했다.
  Linux는 창 목록·커서가 없어 바닥만 걷는다.
  Windows에서는 오버레이가 처음 가상 데스크톱에만 있다(tao에 모든 데스크톱에 보이기가 없다).
- 테스트: Rust 129개, 프런트엔드 78개가 통과한다(설정 테스트 Rust 21개, 프런트엔드 4개 추가).
  2026-11-04에 타입 검사와 Windows `cargo check --target x86_64-pc-windows-gnu --all-targets`도 확인했다.
  2026-11-05에 회사 PC(Windows 11, MSVC)에서 두 테스트를 직접 돌려 모두 통과했다.
- 펫끼리 코 인사, 따라가기·술래잡기, 같이 낮잠, 자리 비켜주기를 구현했다(2026-11-02).
  2026-11-03에 사용자가 실제 앱에서 보고 움직임에 어색한 데가 없다고 확인했다. 같은 날 `SocialConfig` 필드와
  `social_service.rs`, `spacing_service.rs`의 함수에 설명 주석을 달았다(동작 변경 없음).
  가까이 서 있거나 걷는 둘은 서로 마주 보고 4초 동안 킁킁거린다. 따라가기와 술래잡기는 기존 걷기·질주를 쓰고,
  조는 개체나 자는 개체 옆에 빈자리가 있으면 걸어가 같은 자세로 쉰다. 충돌 직전에는 멈춰 돌아서며,
  충분히 떨어진 거리에서 경로가 확보되면 웅크리기 → 뛰어넘기 → 착지를 한다. 원본·앱용 그림과 스냅샷 형식은 변경하지 않았다.
  입력 중단, 세 마리의 참여 중복, 발판 소실·구간 분리, 최대 틱 0.1초에서의 충돌, 낮잠 자리 부족,
  뛰어넘기 착지 구간 확보, 겹친 위치에 놓은 뒤 빈자리 착지를 테스트했다. 여섯 마리의 2분 시뮬레이션에서도 지상 간격을 확인했다.
- 토끼 시트 14개를 모두 쓴다(`interact/sniff-idle-motion`은 `idle/`의 것과 같은 파일이라 `idle/` 쪽을 쓴다).
- 실제 앱에서 사용자가 확인한 것(2026-11-01): 달리기(288pt/s, 1.5~3초)가 잘 뛴다. 졸기·잠·뒹굴기에서 일어나기가 자연스럽다.
  누운 그림의 발 위치는 티 나지 않는다. 클릭과 끌기 구분(4pt, 0.25초)이 잘 된다.
  실행할 때와 토끼를 클릭하거나 끌 때 쓰던 창의 키보드 포커스가 그대로 남는다(macOS, 고친 뒤).
- 실제 앱에서 아직 눈으로 확인하지 못한 것: 머리를 왔다 갔다 하는 쓰다듬기가 손에 맞는지(6pt, 두 번, 머리 영역), 킁킁 반응 거리(110pt)와 빈도,
  Dock으로 뛰어오르기와 그 포물선, 공중 칸의 발 위치,
  펫 위에서 잡기 손 커서가 나오는지, 잔동작이 끝나고 걷기로 넘어갈 때 그림이 튀지 않는지, 펫을 오른쪽 클릭해도 메뉴가 뜨지 않는지.
  오버레이 창은 포커스를 받지 않아서 macOS에서 커서 모양이 바뀌지 않을 수 있다.
- 잡기 판정 영역은 자세와 상관없이 발에서 위로 몸 가로폭만 한 정사각형이다. 누운 그림은 이보다 납작하고 넓다.
- 강아지 준비(2026-11-08): 사용자가 `public/sprites/models/`에 넣은 모델 원화 2장을 사용자 요청으로 `assets/sprites/models/`로 옮겼다(빌드에서 빠진다).
  제작 계획을 `docs/puppy-sprite-plan.md`로 남겼다. 시트는 사용자가 ComfyUI로 만든다. 앱 코드와 `sprite.json`은 아직 바꾸지 않았다.
- 강아지 걷기 시험(2026-11-08~09, 누렁이): 승인된 시트는 아직 없다. 다리만 다시 그린 키포즈, 키포즈로 Wan 한 주기,
  Lightning 없이 정식 20단계까지 해 봤다. 정식 설정은 발이 붙고 몸이 덜 흔들려 반려본보다 낫지만(사용자 판단), 먼쪽 다리가 가늘어지는 흠은 남았다.
  경과는 `docs/puppy-sprite-plan.md`의 "제작 방식"에 있다.

## 다음 할 일

펫끼리 네 가지 상호작용은 v0.2.0으로 배포했고, 사용자가 실제 앱에서 움직임이 자연스럽다고 확인했다(2026-11-03).
간격이나 빈도는 이제 설정 창 고급 탭에서 바로 고쳐 볼 수 있다. 몸폭 80pt 기준 실제 거리는 위 "시뮬레이션 수치" 표에 있다.

0. macOS 정식 서명과 공증(사용자는 Apple 개발자 등록이 돼 있다, 2026-11-10).
   - 사용자가 `Developer ID Application` 인증서를 만들어 이 맥 키체인에 넣는다(Xcode > Settings > Accounts > Manage Certificates, 또는 developer.apple.com).
   - 공증 자격 증명을 키체인 프로필로 저장한다: `xcrun notarytool store-credentials pawse-notary --apple-id <Apple ID> --team-id <팀 ID>`(앱 암호 필요).
   - 그다음 `npm run release -- --targets macos --notary-profile pawse-notary`로 빌드하면 `Developer ID`로 서명·공증된다. 공증 경로는 아직 한 번도 돌려 보지 않았다.
   - 새 서명(하드닝 런타임 켜짐)으로 앱이 정상 실행되는지, 손쉬운 사용 권한을 다시 받는지 확인한다. 서명이 바뀌면 권한 목록의 기존 항목이 맞지 않을 수 있다.
   - 다음 릴리스는 0.3.0으로 낸다(사용자 결정, 2026-11-12). 설정 창(`19e7fe7`)과 이 서명 수정이 들어간다. v0.1.0, v0.2.0 설치 파일은 교체하지 않는다.
     `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`의 버전을 올리고 `docs/release-notes/v0.3.0.md`를 새로 쓴다.
     macOS 안내는 실제 서명 상태에 맞춘다(공증되면 안내가 필요 없고, 임시 서명이면 "그래도 열기"를 안내한다).
1. 설정 창을 실제 앱에서 확인한다(2026-11-04 구현, 화면은 아직 보지 못함).
   - 트레이 "설정"으로 창이 뜨고 앞으로 오는지, 다시 누르면 같은 창이 앞으로 오는지, 닫았다 다시 열 수 있는지. 창에서 키보드 입력이 되는지.
   - 고급 탭에서 값을 바꾸면 펫에게 바로 반영되는지(예: 몸 크기, 걷기 확률), 앱을 다시 켜도 남는지, "기본값으로"와 "모두 기본값으로".
   - 최소가 최대보다 커지게 고치면 입력란 아래에 오류가 뜨는지. 백분율 입력(예: 30%)이 0.3으로 저장되는지(`settings.json`).
   - 자동 실행 켜기·끄기. 개발 실행에서 켜면 `target/debug/pawse`가 등록되므로 확인 뒤 끈다.
     설치본에서는 macOS `~/Library/LaunchAgents/pawse.plist`, Windows `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
     (auto-launch 기본값이라 관리자 권한으로 실행 중이면 HKLM에 쓴다). 회사 PC NAC에서 막히면 그때 조치한다.
   - Windows: 설정 파일은 `%APPDATA%\com.pawse.app\settings.json`. 창을 트레이에서 열 때 멈추지 않는지(비동기로 만든다).
2. 실제 앱에서 눈으로 확인하고 수치를 다듬는다. 시트는 모두 행동으로 연결했다(사용자의 처음 목표: "동작을 여러 개 두어 자연스럽게").
   위 "현재 상태"의 확인하지 못한 목록을 본다. 수치는 대부분 `SimConfig`에 있고, 그림 길이와 묶인 값은 테스트가 짝을 검사한다.
   - (선택) 잡을 때 들리는 칸(drag-and-drop 2~6)과 놓은 뒤 내려오는 칸(18~27)은 아직 쓰지 않는다.
3. 강아지(누렁이, 말티즈): 사용자가 `docs/puppy-sprite-plan.md`대로 ComfyUI에서 시트를 만드는 중이다. 시트가 오면 그 문서의 "그림이 오면 할 일"을 본다.
   - 생성은 Lightning 없이 정식 설정만 쓴다(사용자 제안, 2026-11-09). 시드 여러 개를 한 번에 큐에 넣어 자리를 비운 동안 돌리고,
     결과는 claude.ai 검토 페이지(휴대폰에서도 재생됨)에 올려 고른다. 같은 시드라도 장 수를 바꾸면 움직임이 달라지므로 고를 때와 같은 장 수로 만든다.
   - 정리 스크립트를 강아지 시트에 맞게 고친다(지금은 토끼 원본 전용).
   - 여러 동물을 함께 두는 구조: 종별 스프라이트 폴더와 `sprite.json`, 종별 데려오기 메뉴, 종별로 그림 길이에 묶인 `SimConfig` 값.
   - 기지개 시트를 잠의 마무리로 쓰려면 `outro`가 다른 시트를 가리킬 수 있게 계약을 넓힌다.
4. Windows: 회사 PC에서 잘 돈다고 사용자가 확인했다(2026-11-03). 문제가 생기면 아래부터 본다.
   - **펫이 바닥에서 떠 보이던 문제(2026-11-04 보고, 2026-11-05 원인 확인·수정)**: 오버레이 창이 모니터보다 사방으로 8px씩 커진 채
     (-8, -8)에 놓여 있었다(회사 PC, Windows 11, 배율 100% 모니터 2대, 주 모니터 2560x1440에서 창이 (-8,-8)-(2568,1448)).
     그림은 창 왼쪽 위 기준으로 그리므로 모든 펫이 8px 위·왼쪽으로 밀려 보였다. 작업 영역과 작업 표시줄은 정확했고 발판 계산도 맞았다.
     창을 (0,0) 2560x1440으로 되돌리자 바로 작업 표시줄과 창 윗변에 붙었다. 새로 실행하면 처음부터 정확하게 놓인다.
     어긋난 프로세스는 11-03 아침부터 이틀 켜져 있었고, 그동안 최신 대기 모드(점심, 밤)를 드나들었다. 절전 중 모니터 연결이 끊기거나
     배율 변경이 생겨 Windows가 창을 옮긴 것으로 보지만, 실제 계기는 재현하지 못했다. 예전 구현은 `ScaleFactorChanged`에서만 다시 맞췄고, 그마저 tao가 덮어썼다.
     이제 창이 옮겨지거나 크기가 바뀔 때마다 다시 맞춘다(위 "Windows 좌표"). 다음에 절전에서 돌아온 뒤 로그에 `다시 맞춘다` 줄이 있으면 계기를 확인한 것이다.
     남은 한계: 모니터 목록과 배율은 실행할 때 한 번만 읽는다. 모니터 배치나 배율이 실제로 바뀌면 발판·오버레이가 옛 값을 따른다(다시 실행하면 맞는다).
   빌드는 맥에서 `npm run release -- --targets windows`(colima 도커 컨테이너에서 cargo-xwin 교차 빌드, 캐시가 있으면 몇 분) 또는 Windows에서 `npm run tauri dev`.
   - 설치 파일은 기본 설정이라 사용자 계정(`%LOCALAPPDATA%`)에 설치되고, WebView2가 없으면 처음 설치할 때 인터넷으로 받는다(폐쇄망 Windows 10은 막힐 수 있다).
     서명이 없어서 SmartScreen 경고가 뜰 수 있다.
   - 발판이 이상하면: 트레이의 발판 표시로 선이 창 테두리와 맞는지, 엉뚱한 투명 창이 발판이나 가림막이 되지 않는지 본다.
   - 클릭할 때 쓰던 창의 포커스가 사라지면 `WS_EX_NOACTIVATE`, 펫이 없는 곳의 클릭이 아래 창으로 가지 않으면 커서 통과 처리를 본다.
   - 배율이 다른 모니터를 함께 쓸 때 오버레이와 펫 위치가 어긋날 수 있다(위 "Windows 좌표").
   - 회사 PC NAC: 설치나 로그 쓰기(`%LOCALAPPDATA%` 아래)가 막히면 그때 조치한다.
5. 정리
   - 강아지 파일 `public/sprites/idle.png`, `run.png`(빌드에 약 290KB)는 사용자가 나중에 강아지를 추가할 때 참고하려고 그대로 둔다(2026-11-01 결정).
     옮기거나 지우지 않는다. `public/sprites/puppy/`도 사용자가 만든 폴더다(하위 `idle/`, `run/`은 비어 있다).
   - `docs/Running.png` 스크린샷이 아직 강아지다.
   - (선택) `scripts/lib/docker.mjs`의 제외 목록에 `./assets`를 추가한다.
6. 나중에: 창과의 상호작용(WorkCat처럼)
   - 새 권한 없이: 창 옆면 타기, 앞쪽 창이 가리는 만큼 잘라 그려 창 뒤에 숨기, 창을 흔들면 휘청이다 떨어지기.
   - 손쉬운 사용 권한(Dock 때문에 이미 받는다)으로: 창 밀기, 매달려 끌어내리기. 거슬릴 수 있으니 켜고 끄는 옵션으로 둔다.
   - 피할 것: 화면 기록 권한(창 제목·내용), 입력 모니터링 권한.
