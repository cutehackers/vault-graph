# 6. vg intent check와 import 명령 (vg)

## id

6

## title

vg intent check와 import 명령 (vg)

## goal

사람과 bake가 vg intent check와 vg intent import를 부른다. 보고는 종료 코드를 바꾸지 않고 파일 쓰기는 import만 한다.

## units

D1, D10, D11, I3, I4, F7, A1, A2, A4, A5, A6, A8, A9, A10, A11

## design relations

M6 (bake spec show로 읽는다: bake spec show 2026-12-09-intent-layer-from-bake-spec M6)

## files

- engine/crates/vg-cli/src/intent.rs
- engine/crates/vg-cli/src/main.rs
- engine/crates/vg-cli/tests/intent.rs
- engine/crates/vg-cli/tests/fixtures/spec-export.json

## blockers

3, 4

## checks

- engine/crates/vg-cli/tests/intent.rs
- 수동: vg-verify의 Cargo.toml에 vg-build와 vg-reason이 없고, intent 코드에 모델 호출과 HTML·마크다운 해석 코드가 없는지 읽어 본다

## done-when

- [ ] <file|->로 표준 입력을 받는다.
- [ ] check는 .vg에 아무것도 쓰지 않는다.
- [ ] import는 check와 같은 보고에 쓴 경로 한 줄을 더한다.
- [ ] frame과 어긋나도 종료 코드는 0이다.
- [ ] 깨진 JSON, .vg 없음(vg init 안내), 잠금 실패는 1이고 파일은 그대로다.
- [ ] 두 번 넣기 바이트 비교, 블록 순서 섞기, 같은 ID를 가진 두 스펙, 다시 넣을 때 경고, 폴더 밖 파일 바이트 불변, 잘못된 JSON 다섯 경우를 테스트한다.
- [ ] 계약은 vg-model, 파일은 vg-store, 보고는 vg-verify, 명령은 vg-cli에 있고 vg 코드에 HTML이나 마크다운 스펙을 해석하는 부분이 없다.
