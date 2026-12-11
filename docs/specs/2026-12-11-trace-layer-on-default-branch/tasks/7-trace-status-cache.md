# 7. 기록 상태와 마지막 tip cache

## id

7

## title

기록 상태와 마지막 tip cache

## goal

기록기, hook, doctor가 running, done, failed 상태와 마지막 기록 commit cache를 한 곳에서 읽고 쓴다.

## units

D13, D20, F3, F12, F15

## files

- engine/crates/vg-cli/src/trace_status.rs
- engine/crates/vg-cli/src/main.rs

## blockers

(없음) 웨이브 W1. main.rs에는 mod 줄 하나만 더한다

## checks

- engine/crates/vg-cli/src/trace_status.rs (파일 안의 시험)

## done-when

- [ ] cache/trace-status가 상태, 마지막 commit, 건수, 오류 글을 담고, running인데 기록기 프로세스가 없으면 failed로 읽힌다.
- [ ] 알린 상태에 표시를 남겨 같은 끝남이나 실패를 다시 알리지 않는다.
- [ ] cache/trace-tip이 마지막 commit, 브랜치, 모드를 담고 파일을 다 쓴 뒤에만 바뀐다.
- [ ] 마지막 commit이 tip의 조상이 아니거나 브랜치나 모드가 다르거나 cache가 없으면 처음부터 다시 만들어야 한다고 알려 준다.
- [ ] main.rs에는 mod trace_status; 줄만 더하고 파일 안의 시험이 돈다.
