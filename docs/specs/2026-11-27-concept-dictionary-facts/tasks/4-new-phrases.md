# 4. 새 개념 말을 Vault별로 세는 목록 파일을 만든다

## id
4

## title
새 개념 말을 Vault별로 세는 목록 파일을 만든다

## goal
작업기가 모델이 쓴 `new:` 말을 Graph Home에 part 수와 함께 쌓고, 제안 명령이 그 목록을 읽을 수 있다. 목록이 깨지거나 쓰기가 실패해도 job은 끝난다. spec §2 Intent 중 "사람이 인증할 재료를 모은다"를 맡는다.

## units
D9, I2, I6, F13, A9

## files
- src/vault_graph/interface/composition/adapters/concept_phrases.py
- tests/test_concept_phrases.py

## blockers
없음

## checks
- tests/test_concept_phrases.py (A9)

## done-when
- [ ] `<graph-home>/concepts/new-phrases.json`을 Vault root별로 읽고 쓴다. 말, 나온 part 수, 예시 사실 하나, 제안 상태를 적는다.
- [ ] `record`가 대소문자와 앞뒤 공백만 다른 말을 한 말로 세고 같은 part는 한 번만 센다. 다른 Vault의 같은 말은 따로 센다.
- [ ] 깨진 파일은 빈 목록으로 보고 경고 한 줄을 남긴 뒤 새로 쓴다. 쓰기가 실패해도 예외가 밖으로 나가지 않는다.
- [ ] 이 목록은 사전에 들어가지 않는다. 사전 이름과 같은 말은 세지 않는 규칙은 호출하는 쪽이 지킨다.
- [ ] `tests/test_concept_phrases.py`가 A9를 담고 통과한다.
