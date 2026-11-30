# 3. `run_attach_facts`에 `replace_v1`과 `replaced` 결과를 더하고 계약 v2 문서를 고친다

## id
3

## title
`run_attach_facts`에 `replace_v1`과 `replaced` 결과를 더하고 계약 v2 문서를 고친다

## goal
backfill이 v1 part에 `--replace-v1`을 붙여 Vault 명령으로만 첨부를 바꿀 수 있다. spec §2 Intent의 "v1만 교체 허용"을 맡는다.

## units
D15, A11

## files
- src/vault_graph/interface/composition/adapters/vault_attach_facts_cli.py
- docs/contracts/vault-session-facts-v2.md
- tests/test_vault_attach_facts_cli.py

## blockers
없음

## checks
- tests/test_vault_attach_facts_cli.py (A4의 holder는 task 6이고 이 파일은 그쪽 checks에도 있다)
- 수동: `docs/contracts/vault-session-facts-v2.md`를 읽고 vault-builder의 `--replace-v1` 구현과 맞춰 본다 (A11)

## done-when
- [ ] `run_attach_facts(..., replace_v1=False)`는 `replace_v1`이 참일 때만 `--replace-v1`을 명령 줄에 붙인다.
- [ ] 결과에 `replaced`를 더한다. `replaced`와 종료 0은 `replaced`, 다른 종료 코드는 `failed`다. 기존 `written`, `exists`, `rejected`, `writer_missing` 동작은 그대로다.
- [ ] `sessions attach-facts --help`를 돌려 `--replace-v1` 지원을 확인하는 함수가 있다. 옵션이 없거나 도움말 명령이 실패하면 "없음"을 돌려준다.
- [ ] 계약 v2 문서에 v1 첨부일 때만 바뀌는 조건, `replaced` 종료 0, v2 첨부의 `exists`, `/1`과 함께 온 옵션의 `bad_input`을 적는다. v1 계약 문서는 바꾸지 않는다.
- [ ] `tests/test_vault_attach_facts_cli.py`는 가짜 Vault `cli.py`로 돌고 통과한다.
