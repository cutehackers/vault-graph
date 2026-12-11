# 13. import 풀이: 세 가지 꼴과 언어 표

## id

13

## title

import 풀이: 세 가지 꼴과 언어 표

## goal

import가 가리키는 대상을 프로젝트 파일, 프로젝트 밖, 못 풂 중 하나로 푼다.

## units

D26, D30, F18, A21

## files

- engine/crates/vg-verify/src/import_resolve/mod.rs
- engine/crates/vg-verify/src/import_resolve/manifest.rs
- engine/crates/vg-verify/src/code_facts/mod.rs
- engine/crates/vg-verify/src/code_facts/ast_grep.rs
- engine/crates/vg-verify/src/code_facts/kinds.rs
- engine/crates/vg-verify/src/code_facts/lang/
- engine/crates/vg-verify/src/lib.rs
- engine/crates/vg-verify/tests/import_resolve.rs
- engine/crates/vg-verify/tests/import_resolve/
- engine/crates/vg-verify/tests/code_facts/

## blockers

2, 3, 4

## checks

- engine/crates/vg-verify/tests/import_resolve.rs

## done-when

- [ ] import에서 가져오는 대상 글을 줄 글과 함께 뽑는다.
- [ ] 상대 경로, 앞부분 바꾸기, 이름을 경로로 바꾸기 세 꼴을 한 곳에서 계산한다.
- [ ] 언어 표는 구분자, 후보 파일 형태, 프로젝트 밖 이름만 준다.
- [ ] 앞부분은 Cargo.toml, go.mod, tsconfig.json, package.json, pubspec.yaml, pyproject에서 그때 읽는다.
- [ ] 켠 언어마다 예제 프로젝트에서 기대한 파일, 프로젝트 밖, 못 풂이 나온다.
