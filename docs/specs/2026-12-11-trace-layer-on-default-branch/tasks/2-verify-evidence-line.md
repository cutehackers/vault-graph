# 2. IntentFinding의 근거 줄 칸

## id

2

## title

IntentFinding의 근거 줄 칸

## goal

검사 결과가 근거 글과 따로 근거 줄을 담고, vg verify 출력은 그대로다.

## units

D2, I3, A4

## files

- engine/crates/vg-verify/src/intent_check.rs
- engine/crates/vg-verify/src/invariant_check.rs
- engine/crates/vg-verify/src/relation_check.rs
- engine/crates/vg-verify/tests/intent_check.rs
- engine/crates/vg-verify/tests/import_resolve.rs
- engine/crates/vg-cli/src/intent.rs

## blockers

(없음) 웨이브 W1

## checks

- engine/crates/vg-verify/tests/intent_check.rs

## done-when

- [ ] 정의 줄, 첫 시험 줄, import 줄이 줄 칸에 들어가고 없으면 비어 있다.
- [ ] 줄은 앞뒤 공백만 떼고 " 외 N개"나 " (보고서 통과)"가 붙지 않으며 그 commit의 파일에 실제로 있는 한 줄이다.
- [ ] 새 줄 칸은 화면에 찍지 않고 vg verify의 결과 줄은 변경 전과 바이트까지 같다.
