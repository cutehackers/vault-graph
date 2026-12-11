# 1. Trace 연결의 상태 판정 함수

## id

1

## title

Trace 연결의 상태 판정 함수 (vg-verify)

## goal

vg-verify의 함수 하나가 Trace 연결마다 살아 있음, Drift, 지난 기록, 판정 안 함 가운데 상태 하나를 돌려준다. verify, doctor, 두 읽기 명령, hook이 같은 판정을 쓸 수 있다.

## units

D2, D5, D6, D7, D12, I2, I4, F3, F5, F9, A3, A6

## files

- engine/crates/vg-verify/src/trace_drift.rs
- engine/crates/vg-verify/src/lib.rs
- engine/crates/vg-verify/src/intent_check.rs
- engine/crates/vg-verify/src/relation_check.rs
- engine/crates/vg-verify/src/invariant_check.rs
- engine/crates/vg-verify/tests/trace_drift.rs

## blockers

없음 (웨이브 W1). 구현 전에 7단계가 main에 들어왔는지 보고, TraceLink의 칸 이름과 vg-store의 Trace 읽기 함수의 모양을 확인한다.

## checks

- engine/crates/vg-verify/tests/trace_drift.rs

## done-when

- [ ] 판정 함수가 Trace 연결, Intent layer, 파일 읽기 함수, commit 조상 확인 함수를 받아 연결마다 상태 하나를 돌려주고, 파일 쓰기와 모델과 코드 reader를 쓰지 않는다.
- [ ] 들여쓰기만 바뀐 줄은 살아 있고, 한 글자가 바뀐 줄과 없는 파일과 읽기 오류는 Drift다. 같은 줄 둘 가운데 하나만 지우면 살아 있고 둘 다 지우면 Drift다.
- [ ] 약속되지 않은 자리와 대체된 항목과 지워진 항목의 연결은 past다. 같은 항목과 자리의 다른 파일 연결이 살아 있으면 옛 연결은 past이고, 새 연결도 죽으면 둘 다 Drift다.
- [ ] 조상이 아닌 commit의 연결과 `..`이나 절대 경로의 연결은 unchecked이고 읽기 함수가 불리지 않는다. intent 파일이 깨진 스펙의 연결은 past가 아니라 unchecked다.
- [ ] 코드 위치, 설계 관계, 불변 조건의 자리 글을 만드는 코드가 한 곳으로 모였고, 그것으로 만든 약속된 자리 목록이 같은 layer의 검사 결과의 항목과 자리와 같다. 기존 vg-verify 시험이 그대로 통과한다.
