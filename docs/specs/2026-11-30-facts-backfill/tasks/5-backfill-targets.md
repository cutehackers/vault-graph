# 5. backfill 대상 찾기를 만든다

## id
5

## title
backfill 대상 찾기를 만든다

## goal
연결된 모든 Vault에서 첨부가 없거나 v1인 v2 part를 정해진 순서로 찾을 수 있다. spec §2 Intent의 "모든 vault를 하는데"와 "v2로 다시 만듦"의 범위를 맡는다.

## units
D2, D3, F10, A1

## files
- src/vault_graph/interface/composition/adapters/fact_backfill.py
- tests/test_fact_backfill.py

## blockers
없음

## checks
- tests/test_fact_backfill.py (A1)

## done-when
- [ ] Vault 목록은 `vault-map.json`에서 읽고 이름순으로 돈다.
- [ ] `raw/sessions/` 아래 `.md` 중 `.facts.md`가 아닌 파일을 재귀로 보고, `schema: vault-session/v2`이고 `session_id`가 있는 part만 받는다.
- [ ] 옆 `.facts.md`가 없으면 `none`, `vault-session-facts/v1`이면 `v1`이고 `v2`는 대상이 아니다. 모르는 schema나 읽을 수 없는 첨부는 한 줄로 알리고 뺀다. v1 세션 파일은 대상이 아니다.
- [ ] Vault 안에서는 `none` part를 먼저, 그다음 `v1` part를 경로순으로 돈다.
- [ ] root가 없으면 `failed vault_missing` 한 줄 뒤 다음 Vault로 가고, `raw/sessions/`가 없으면 대상 0이다.
- [ ] `tests/test_fact_backfill.py`가 A1을 담고 통과한다. 두 파일은 task 6, 7이 이어서 고친다.
