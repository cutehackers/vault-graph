# 14. 코드 그림으로 관계와 새 연결을 판정한다

## id

14

## title

코드 그림으로 관계와 새 연결을 판정한다

## goal

설계 관계와 새 연결을 이름 비교 없이 코드 그림의 화살표로 판정한다.

## units

D7, D11, D15, D29, A3, A6

## files

- engine/crates/vg-verify/src/code_graph.rs
- engine/crates/vg-verify/src/relation_check.rs
- engine/crates/vg-verify/src/new_links.rs
- engine/crates/vg-verify/src/intent_check.rs
- engine/crates/vg-verify/src/lib.rs
- engine/crates/vg-verify/tests/intent_check.rs
- engine/crates/vg-cli/src/gitflow.rs
- engine/crates/vg-cli/src/intent.rs
- engine/crates/vg-cli/tests/verify.rs
- engine/ARCHITECTURE.md

## blockers

6, 10, 13

## checks

- engine/crates/vg-verify/tests/intent_check.rs
- engine/crates/vg-cli/tests/verify.rs

## done-when

- [ ] 지도 속 파일의 연결을 풀어 파일 사이 화살표를 만들고 개념 지도로 개념 사이 화살표로 올린다.
- [ ] A에서 B로 가는 화살표가 있으면 Convergence, 모두 풀렸는데 없으면 Absence, 못 푼 연결이 있으면 확인 못 함이다.
- [ ] 이름 맞춤과 경로 끝 맞춤을 없앤다.
- [ ] 새 연결은 diff에 든 지도 속 파일을 기준 commit과 지금에서 풀어 지금만 있는 화살표로 찾는다.
- [ ] 다른 모듈의 같은 이름과 외부 라이브러리 이름으로는 통과하지 않는다.
