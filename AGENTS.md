# 작업 안내

pawse는 macOS용 데스크톱 펫이다(Tauri 2 + React). 지금 동물은 토끼다.

작업을 시작하기 전에 `docs/development-notes.md`를 읽는다. 현재 상태, 사용자와 정한 원칙, 다음 할 일이 있다.
스프라이트 설정 형식은 `docs/sprite-contract.md`에 있다.

## 꼭 지킬 것

- 그림은 사용자가 만든다. 코드로 그림을 그리거나 고쳐 그리지 않는다.
- `assets/sprites/`의 원본은 고치거나 옮기거나 정리하지 않는다.
- 그림 용량을 줄일 때 손실 압축을 쓰지 않는다.
- Rust 파일을 에디터 자동 포맷(rustfmt 기본값)으로 저장하지 않는다. 제어문 중괄호를 다음 줄에 두는 기존 모양이 깨진다.
- 작업을 마치면 `docs/development-notes.md`의 "현재 상태"와 "다음 할 일"을 고치고, 바뀐 내용에 맞춰 `README.md`와 `docs/sprite-contract.md`도 고친다.
- 커밋과 브랜치는 사용자가 요청할 때만 만든다.

## 명령

- 실행: `npm run tauri dev`
- 검증: `npx tsc --noEmit -p .`, `npm test`, `npm run test:rust`
- 스프라이트 정리: `python3 scripts/sprites/clean_sheets.py`

## 스타일

- 주석과 문서는 한국어, 커밋 메시지는 영어 conventional commits.
- Rust 테스트는 각 파일 안의 `mod tests`에 둔다.
- TS는 `lib: ES2020` 범위의 API만 쓴다.
