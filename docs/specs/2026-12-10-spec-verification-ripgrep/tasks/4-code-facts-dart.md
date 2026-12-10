# 4. Dart 읽기와 골든 테스트 전체 확인

## id

4

## title

Dart 읽기와 골든 테스트 전체 확인

## goal

Dart 정의와 import를 읽고, 켠 여덟 언어의 골든 테스트가 모두 통과함을 확인한다.

## units

A16, F16, D28, D26, R10

## files

- engine/crates/vg-verify/src/code_facts/lang/dart.rs
- engine/crates/vg-verify/tests/code_facts/dart/ (예제와 기대 사실)
- engine/crates/vg-verify/tests/code_facts.rs

## blockers

2, 3

## checks

- engine/crates/vg-verify/tests/code_facts.rs

## done-when

- [ ] Dart 정의 노드 종류(class, 함수 등)를 공통 노드 표에 더한다.
- [ ] Dart import 줄을 읽는다.
- [ ] 켠 여덟 언어마다 골든 테스트가 기대 사실과 같다.
- [ ] 켠 언어마다 outline 규칙이 하나 이상 읽히고, 읽지 못하면 오류로 멈춘다.
