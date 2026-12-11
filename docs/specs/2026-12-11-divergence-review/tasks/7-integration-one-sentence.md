# 7. 한 문장 정리 통합 확인

## id
7

## title
한 문장으로 목록 전체를 정리하고 다섯 자리에서 숨는지 한 시나리오로 닫는다

## goal
"1번은 스펙에 추가, 나머지는 구현 세부" 한 문장이 목록 전체를 정리하고, 구현 세부 쌍이 다섯 자리 어디에도 다시 나오지 않음을 테스트로 확인한다. 나중에와 빠진 번호는 기록되지 않는다.

## units
D4, D5, D10, A4

## files
- engine/crates/vg-cli/tests/new_links.rs
- 테스트가 드러내는 결함을 고친 src 파일 (구현자가 이 목록에 더한다)

## blockers
3, 4, 5, 6

## checks
- engine/crates/vg-cli/tests/new_links.rs

## done-when
- [ ] 세 줄 목록에 to_spec 1, detail 2와 3을 넘기면 판단 줄 셋이 생긴다
- [ ] vg verify, Stop hook, vg new-links, vg diff, 뷰어 자료 어디에도 2와 3의 쌍이 줄로 없고 숨긴 수는 2다
- [ ] 다른 목록에서 2번만 스펙에 추가로 답하면 1과 3은 기록되지 않고 다음 세션에 다시 나온다
