# 6. part마다 추출해 `/2`로 보내고 상태 파일에 적는 실행 루프를 만든다

## id
6

## title
part마다 추출해 `/2`로 보내고 상태 파일에 적는 실행 루프를 만든다

## goal
llama-server 설정으로 part를 추출해 Vault 명령으로만 첨부를 쓸 수 있다. `/1`은 보내지 않고 claude도 부르지 않으며, 결과가 같은 part는 다음 실행에서 뺀다. spec §2 Intent의 "v2로 다시 만듦"과 "claude로 넘어가지 않음"을 맡는다.

## units
D5, D6, D8, D17, I1, I2, I3, F1, F2, F3, F9, A2, A3, A4, A6

## files
- src/vault_graph/interface/composition/adapters/fact_backfill.py
- tests/test_fact_backfill.py
- tests/test_vault_attach_facts_cli.py

## blockers
3, 4, 5

## checks
- tests/test_fact_backfill.py
- tests/test_vault_attach_facts_cli.py

## done-when
- [ ] 추출기 설정은 `facts.json`이 `llama-server`나 `auto`면 그 endpoint와 model, `claude`면 기본 llama-server 설정이다. `enabled`는 보지 않고 `facts.json`이 깨졌으면 기본값이다.
- [ ] part마다 task 4의 함수로 추출한다. `auto` 선택과 claude 추출기 생성은 없고, 같은 part를 두 번 돌리면 두 번째는 추출기를 부르지 않는다. claude 추출기 생성 함수를 예외로 바꿔 끼워도 실행이 끝난다.
- [ ] 입력은 `/2`만 보낸다. `bad_input` 거부를 받으면 그 part를 남기고 그 Vault의 남은 part를 건너뛰며 `blocked: input/2`로 보고한다. 다른 Vault는 계속 돈다. 캐시 덕분에 다음 실행은 추출기를 부르지 않고 보낸다.
- [ ] `bad_concept` 같은 다른 `/2` 거부는 그 part만 상태 파일에 `rejected`로 적는다.
- [ ] v1 part에만 `--replace-v1`을 붙인다. Vault의 첫 v1 part 전에 도움말을 한 번 확인한다. 옵션이 없으면 그 Vault의 v1 part는 추출 없이 `blocked: replace-v1`이고 첨부 없는 part는 그대로 처리한다. 첨부 없는 part에는 옵션을 붙이지 않는다.
- [ ] `exists` 결과는 끝난 part로 센다. 보내기 전에 v1 첨부가 생긴 part는 다음 실행에서 v1 대상으로 다시 잡힌다.
- [ ] backfill이 Vault 폴더에 직접 만들거나 지우는 파일은 없다.
- [ ] `facts/backfill-state.json`에 Vault root별로 part 경로, 결과(`no_facts`, `unreadable`, `rejected`와 이유), `source_sha256`, 시각을 적는다. 경로와 sha가 같으면 대상에서 빼고, sha가 바뀌거나 `--retry-skipped`면 다시 대상이다.
- [ ] 서버 실패, 시간 초과, 마감은 상태 파일에 적지 않는다. 깨진 상태 파일은 경고 한 줄과 함께 새로 쓴다.
- [ ] `tests/test_vault_attach_facts_cli.py`는 task 3이 만든 파일이다. 이 task는 A4에 필요한 시험만 더하고 task 3의 시험은 지우지 않는다.
- [ ] 테스트는 가짜 attach 실행기와 가짜 Vault `cli.py`로 돌고 A2, A3, A4, A6이 통과한다.
