# 10. session-start 백그라운드 기록과 한 번 알림

## id

10

## title

session-start 백그라운드 기록과 한 번 알림

## goal

session-start가 tip만 보고 기록기를 떨어뜨려 띄운 뒤 기다리지 않고 돌아오며, 다음 hook이 끝남과 실패를 한 번 알린다.

## units

D19, D20, F1, F15, F16, A10, A22, A23

## files

- engine/crates/vg-cli/src/hooks.rs
- engine/crates/vg-cli/tests/hooks.rs

## blockers

7, 8 (웨이브 W6)

## checks

- engine/crates/vg-cli/tests/hooks.rs

## done-when

- [ ] session-start는 git rev-parse 한 번으로 tip을 읽어 cache/trace-tip과 비교하고, 같으면 기록기를 띄우지 않고 상태도 바꾸지 않는다.
- [ ] tip이 움직였으면 vg trace record를 떨어진 프로세스로 띄우고 기다리지 않는다. 출력 없이 exit 0이고 기록이 몇 초 걸려도 그때 상태는 running이며, 끝나면 Trace가 생긴다.
- [ ] 기록 브랜치가 없으면 기록기를 띄우지 않고 출력 없이 exit 0이다.
- [ ] 끝난 뒤 첫 prompt나 pre-tool hook의 additionalContext에 끝남과 건수가, failed나 프로세스 없는 running이면 오류 글이 한 번 나오고 둘째 hook에는 없다.
