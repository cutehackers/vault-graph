# 9. 전체 검증, 실제 Vault 한 번 돌리기, 릴리즈 없음 확인

## id
9

## title
전체 검증, 실제 Vault 한 번 돌리기, 릴리즈 없음 확인

## goal
변경이 저장소 전체 검증과 실제 Vault 한 번에서 문제없고, 릴리즈, PR, 새 branch가 없다는 것을 확인한다. spec §2 Intent의 "릴리즈 없이 commit만"을 맡는다.

## units
D16, A12, A13, A14

## files
없음

## blockers
1, 2, 3, 4, 5, 6, 7, 8

## checks
- 수동: 저장소의 전체 검증(lint, type check, 전체 테스트)을 실행한다 (A12)
- 수동: llama-server를 끈 채 `--replace-v1`이 있는 Vault 도구를 넣은 임시 Vault 복사본에 `run --vault`를 돌리고, 몇 분 뒤 시작·20분 뒤 마감으로 `on`을 걸어 지켜본다 (A13)
- 수동: 작업이 끝난 뒤 새 버전 태그, 새 branch, 이 branch의 PR, AGENTS.md 변경이 없는지 본다 (A14)

## done-when
- [ ] lint, type check, 전체 테스트가 통과하고 `tests/test_fact_worker.py`는 바뀌지 않았다.
- [ ] A13: backfill이 llama-server를 띄우고, 첨부 없는 part에 v2 첨부가 생기고, v1 part가 `replaced`가 된다. claude 프로세스는 없고 끝나면 llama-server도 없다. 예약 실행은 마감 16분 전에 새 호출을 멈추고 마감 전에 서버를 끈다. 서버 최대 메모리와 part당 시간을 적는다(R2, R3 확인).
- [ ] A13에는 `--replace-v1`을 가진 vault-builder 구현이 필요하다. 없으면 이 항목은 막히고 R1로 보고한다.
- [ ] 새 태그, 새 branch, PR이 없고 `git diff main -- AGENTS.md`가 비어 있다. commit은 `feat/jh/facts-backfill`에만 한다.
