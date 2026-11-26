# 3. 작업기가 `/2` 입력을 보내고 거부되면 `/1`로 다시 보낸다

## id
3

## title
작업기가 `/2` 입력을 보내고 거부되면 `/1`로 다시 보낸다

## goal
작업기가 Vault에 보내기 직전에 앵커를 만들어 종류와 앵커를 단 `/2` 입력을 보낸다. 옛 Vault가 거부해도 새 세션의 사실은 `/1`로 검색에 들어간다. spec §2 Intent 전체를 이룬다.

## units
I1, I4, D1, D2, D7, D10, D11, F1, F2, F3, F13, F14, A1, A6, A7, A9, A10, A11, A12, A13, A14

## files
- src/vault_graph/interface/composition/adapters/fact_worker.py
- src/vault_graph/interface/composition/adapters/vault_attach_facts_cli.py
- tests/test_fact_worker.py

## blockers
1, 2

## checks
- tests/test_fact_worker.py (A1, A6, A7, A9, A11, 그리고 A10의 job 쪽)
- 수동: 저장소의 전체 검증(lint, type check, 전체 테스트)을 실행한다 (A12)
- 수동: 이 저장소 파일을 건드린 실제 part 하나를 복사한 임시 Vault 둘(설치된 sgp-981-app 도구, vault-builder main 도구)에 job으로 넣고 `vg facts worker`를 돌린다 (A13)
- 수동: 작업이 끝난 뒤 새 버전 태그, 새 branch, 이 branch의 PR이 없는지 본다 (A14)

## done-when
- [ ] `ATTACH_FACTS_INPUT_SCHEMA_V1`, `ATTACH_FACTS_INPUT_SCHEMA_V2` 두 상수가 있다.
- [ ] `_Exchange.files`(메타 `files=`를 `,`로 나누고 항목마다 `unquote`)와 `_Part.cwd`가 있다.
- [ ] `_attach`가 보내기 직전에 교환마다 앵커를 한 번 만들어 그 교환의 사실 모두에 붙인다. 앵커는 캐시에 들어가지 않는다. 추출기 입력과 schema에는 앵커 칸이 없다.
- [ ] `/2` 사실은 `date`, `text`, `exchange_id` 다음에 값이 있을 때만 `kind`와 `anchors`를 둔다. `concepts`와 빈 목록은 없고, 값이 없는 사실은 세 키만 보낸다.
- [ ] `bad_input` 거부는 `/1`로 한 번 다시 보내고, 같은 실행의 같은 Vault root에는 다음 job부터 `/1`을 보낸다. `message`에 `vault rejected input/2 with bad_input; sent input/1`이 남는다.
- [ ] `bad_kind`, `bad_concept`, `bad_anchor`, `secret` 거부도 `/1`로 한 번 다시 보내지만 그 Vault를 기억하지 않는다. 다른 코드는 다시 보내지 않는다. `/1`도 거부되면 `attach_rejected`로 닫고 Vault는 두 번만 불린다.
- [ ] `/1` 입력의 최상위 키와 사실 키는 이 변경 전과 같다.
- [ ] git 실패 때 job은 `written`으로 끝나고 실패 기록이나 다시 시도가 생기지 않는다. 캐시 항목 파일에 `anchors`, `files`, `commits` 키가 없다.
- [ ] 판 1 캐시만 있으면 추출기를 다시 부르고, 같은 교환을 두 번 돌리면 두 번째는 추출기를 부르지 않고 같은 `kind`를 보낸다.
- [ ] `tests/test_fact_worker.py`가 A1, A6, A7, A9, A10, A11을 담고 통과한다.
- [ ] 저장소 전체 검증이 통과한다 (A12).
- [ ] 수동 실행으로 설치 도구는 `/1` 첨부와 다시 보냈다는 문장이, main 도구는 `vault-session-facts/v2` 첨부와 실제 `files:`, `commits:` 값이 나왔다 (A13).
- [ ] 현재 branch `feat/jh/memory-followups`에 commit만 했고 새 버전 태그, 새 branch, PR이 없다 (A14, D10).
