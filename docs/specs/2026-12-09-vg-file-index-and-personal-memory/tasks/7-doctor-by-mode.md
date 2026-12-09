# 작업 7. check_hooks와 check_mcp의 상태별 판정과 hook 중복 경고

## id

7

## title

check_hooks와 check_mcp의 상태별 판정과 hook 중복 경고

## goal

doctor가 solo mode 설치를 정상으로 보고하고 hook이 두 번 도는 경우를 알린다.

## units

D17, A16

## files

- engine/crates/vg-cli/src/setup.rs
- engine/crates/vg-cli/tests/sharing.rs

## blockers

6

## checks

- engine/crates/vg-cli/tests/sharing.rs

## done-when

- [ ] solo mode로 설치한 저장소의 vg doctor가 hook과 MCP를 성공으로 보고한다.
- [ ] 같은 hook이 두 settings 파일에 있으면 경고한다 (A16).
- [ ] team mode 점검은 지금과 같다.
