# 3. TS/TSX, JS, Python, Go, Java, YAML 읽기와 골든 테스트

## id

3

## title

TS/TSX, JS, Python, Go, Java, YAML 읽기와 골든 테스트

## goal

Dart를 뺀 나머지 언어 파일을 2번 작업의 틀에서 읽는다.

## units

D13, D26, D28

## files

- engine/crates/vg-verify/src/code_facts/lang/ts.rs
- engine/crates/vg-verify/src/code_facts/lang/js.rs
- engine/crates/vg-verify/src/code_facts/lang/python.rs
- engine/crates/vg-verify/src/code_facts/lang/go.rs
- engine/crates/vg-verify/src/code_facts/lang/java.rs
- engine/crates/vg-verify/src/code_facts/lang/yaml.rs
- engine/crates/vg-verify/tests/code_facts/{typescript,tsx,javascript,python,go,java,yaml}/ (예제와 기대 사실)
- engine/crates/vg-verify/tests/code_facts.rs

## blockers

2

## checks

- engine/crates/vg-verify/tests/code_facts.rs

## done-when

- [ ] 언어마다 정의, 맨 위 import, 안쪽 import, 주석으로 끈 import, 문자열 속 이름과 경로, 테스트 함수를 담은 예제와 정렬된 기대 사실이 있다.
- [ ] 언어마다 outline 규칙이 하나 이상 읽힌다.
- [ ] 언어마다 테스트 이름 규약이 한 줄씩 표에 있다.
- [ ] 골든 테스트가 해당 언어에서 기대 사실과 같다.
