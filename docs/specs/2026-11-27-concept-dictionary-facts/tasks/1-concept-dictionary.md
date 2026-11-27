# 1. Vault 페이지에서 개념 사전을 읽고 개념 규칙을 검사한다

## id
1

## title
Vault 페이지에서 개념 사전을 읽고 개념 규칙을 검사한다

## goal
작업기와 이후 질의 설계가 같은 함수로 Vault의 개념 페이지와 별칭에서 사전을 얻고, 모든 개념 말이 계약 §2 규칙을 지키는지 한 곳에서 검사할 수 있다. spec §2 Intent 중 "사전은 Vault 페이지가 기준이다"를 맡는다.

## units
D1, D2, D3, I1, I2, F9, A1, A2

## files
- src/vault_graph/operation/concepts/__init__.py
- src/vault_graph/operation/concepts/concept_dictionary.py
- tests/test_concept_dictionary.py

## blockers
없음

## checks
- tests/test_concept_dictionary.py (A1, A2의 사전 쪽)

## done-when
- [ ] `ConceptEntry`, `read_concept_dictionary(vault_root)`, `valid_concept(text)`가 있다.
- [ ] `type: concept` 페이지는 `title`을 이름으로 쓴다. 맞지 않으면 맞는 첫 별칭을 쓰고, 없으면 뺀다. `deprecated`와 `retired` 페이지는 뺀다.
- [ ] 다른 wiki 페이지는 제목을 쓰지 않고 규칙에 맞는 별칭마다 인증 안 된 씨앗을 만든다. `index`, `log`, `map`, `overview`는 건너뛴다.
- [ ] 이름이 겹치면(대소문자 무시) 개념 페이지, 그다음 경로 순으로 처음 것만 남는다.
- [ ] 같은 Vault를 두 번 읽으면 이름, 별칭, 순서가 같다. Graph Home 파일은 읽지 않는다.
- [ ] `valid_concept`가 1~64자이고 앞뒤 공백, 쉼표, 제어 문자, 줄 구분 문자가 없는 말만 통과시킨다.
- [ ] `tests/test_concept_dictionary.py`가 A1과 A2의 사전 쪽을 담고 통과한다.
