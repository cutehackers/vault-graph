# 7. 불변 조건 확인과 JUnit 보고서

## id

7

## title

불변 조건 확인과 JUnit 보고서

## goal

불변 조건 ID가 붙은 테스트 이름을 찾고, 보고서가 주어지면 그 성패로 Invariant violation을 판정한다.

## units

D12, D22, D23, D24, D25, F3, F12, A13, A15, A18

## design relations

M8 (bake spec show로 읽는다: bake spec show 2026-12-10-spec-verification-ripgrep M8)

## files

- engine/crates/vg-verify/src/invariant_check.rs
- engine/crates/vg-verify/src/test_report.rs
- engine/crates/vg-verify/src/intent_check.rs
- engine/crates/vg-verify/src/lib.rs
- engine/crates/vg-verify/tests/intent_check.rs

## blockers

4, 6

## checks

- engine/crates/vg-verify/tests/intent_check.rs

## done-when

- [ ] ID 규격(i3_…, I-3 …)의 이름을 받고 as i32나 api3_call은 버린다.
- [ ] 덮는 수용 기준이 없거나 이름이 없으면 Absence, check가 "수동:"뿐이면 수용 기준 ID와 함께 확인 못 함이다.
- [ ] 규격에 맞는 줄이 없을 때만 규격 밖 이름 후보를 세 줄까지 까닭과 함께 보인다.
- [ ] 두 스펙이 같은 ID를 한 check 파일에서 쓰면 겹침을 찍고 둘 다 확인 못 함이다. slug 접두어를 붙이면 풀린다.
- [ ] read_junit_report가 접은 이름의 끝이 맞는 testcase를 찾고 하나라도 실패면 Invariant violation이다. 통과면 "보고서 통과"가 붙고 맞는 이름이 없으면 Absence다.
- [ ] Dart의 class RefundRequest 정의와 import 'refund.dart'로 확인이 통과한다.
