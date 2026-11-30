# 지금 코드가 사실 job, 추출, 첨부를 다루는 방식

2026-11-30에 886fadd 코드를 읽어 확인했다. 경로는 `src/vault_graph/` 아래다.

### X1. `vg facts`에는 `on`, `off`, `status`, `worker`만 있고 일괄 재추출 명령은 없다
- source: interface/cli/facts_commands.py:57-152, interface/cli/main.py:31, 123

`worker`는 설정이 꺼져 있으면 큐를 두고 끝난다. 켜져 있으면 `run_fact_worker`로 큐를 한 번 비우고 결과를 끝에 한꺼번에 출력한다.

### X2. 사실 job은 capture hook이 `written` 캡처 하나마다 하나 만든다
- source: interface/cli/hook_commands.py:36-40, 484-528, 560-567

추출이 꺼져 있을 때 캡처한 세션은 큐에 들어가지 않는다. Vault root는 `vault-map.json`에서 이름으로 찾는다. job을 쓴 뒤 `start_fact_worker`로 분리 worker를 띄운다.

### X3. job 파일은 `<graph-home>/facts/queue/<나노초>-<랜덤>.json`이고 `vault`, `vault_root`, `part`만 담는다
- source: interface/composition/adapters/fact_queue.py:1-14, 38-85, 129-132

임시 파일에 쓴 뒤 `os.replace`로 옮긴다. 이름순이 생성순이다. 추출기나 schema 판 같은 옵션 칸은 없다.

### X4. worker는 큐를 생성순으로 비우고, 도중에 들어온 job도 집어 간다
- source: interface/composition/adapters/fact_worker.py:432-464, 911-918

`retry_after`가 아직 안 된 job은 건너뛴다. job마다 실패 로그를 다시 쓰고 `logs/facts-last-job.json`을 쓴다.

### X5. job 흐름은 part 읽기, 추출기 고르기, 캐시와 추출, 새 말 세기, `attach-facts` 순이고 사실이 없으면 첨부를 쓰지 않는다
- source: interface/composition/adapters/fact_worker.py:467-501, 608-653

사실이 비면 job을 지우고 `no_facts`로 끝낸다. 그래서 사실이 없는 part에는 `.facts.md`가 생기지 않는다.

### X6. worker는 `vault-session/v2`이고 `session_id`가 있는 part만 받는다
- source: interface/composition/adapters/fact_worker.py:504-569

나머지는 `part_unreadable`로 닫는다. `source_sha256`은 part 파일 전체의 sha256이다.

### X8. `auto`는 job마다 llama-server `/health`를 보고 200이 아니면 claude를 쓴다
- source: operation/scope/facts_settings.py:114-127, interface/composition/adapters/fact_worker.py:238-242, interface/composition/adapters/fact_extractor_selection.py:23-32

캐시 키와 첨부에는 실제로 고른 추출기가 들어간다.

### X9. llama-server가 도중에 멈추면 `auto`는 남은 job을 claude로 돌리고, 고정 `llama-server`는 남은 job을 30분 뒤 재시도로 남긴다
- source: interface/composition/adapters/fact_worker.py:13-17, 144, 244-255, 728-733, 898-908, interface/composition/adapters/llama_fact_extractor.py:77-82

`auto`에서 llama가 실패한 그 job은 claude로 다시 돌리지 않고 재시도로 남는다. llama 호출 제한은 900초, claude는 600초다.

### X10. 캐시는 교환마다 (추출기, 모델, 판 3, 교환 sha256, 후보 sha256)로 저장하고, 실패한 job도 앞선 호출 결과를 남긴다
- source: interface/composition/adapters/fact_cache.py:1-22, 38-39, 140-144, interface/composition/adapters/fact_worker.py:638-645, 691-706

캐시에 없는 교환은 24,000자 묶음으로 나눠 보낸다. 같은 part를 다시 돌리면 남은 교환만 추출한다.

### X11. worker는 `/2`를 먼저 보내고, Vault가 `bad_input` 등으로 거절하면 `/1`로 다시 보낸다
- source: interface/composition/adapters/fact_worker.py:19-27, 161-162, 797-881

`bad_input`으로 거절한 Vault는 그 run 동안 `/1`을 먼저 보낸다. 그래서 v2를 못 받는 Vault에는 v1 첨부가 쓰인다.

### X12. `run_attach_facts`는 Vault의 `tools/wiki/cli.py sessions attach-facts`를 60초 제한으로 부르고 교체 인자가 없다
- source: interface/composition/adapters/vault_attach_facts_cli.py:1-13, 43-100

결과는 `written`, `exists`, `rejected`, `writer_missing`, `failed`다. vault-graph는 Vault 파일을 직접 쓰지 않는다.

### X14. worker는 추출 전에 `.facts.md`가 있는지 보지 않고, 끝까지 추출한 뒤 `exists`를 성공으로 받는다
- source: interface/composition/adapters/fact_worker.py:68, 467-501, 821-822

첨부가 이미 있는 part를 job으로 넣으면 추출 비용만 들고 파일은 바뀌지 않는다.

### X15. part는 `raw/sessions/` 아래 `.md`이고, 첨부는 `<part에서 .md를 뺀 이름>.facts.md`다
- source: interface/cli/concept_commands.py:59-60, 134-152, interface/composition/adapters/session_migration.py:45, 136-153

`vg concepts pilot`은 `raw/sessions/`를 재귀로 보고 `vault-session/v2`와 `first_turn_at`이 있는 part를 고른다. `vg session migrate`는 `raw/sessions/claude-code/` 한 폴더만 본다.

### X16. 첨부 판은 frontmatter `schema`로 구분하고, part마다 첨부 판을 묻는 함수는 없다
- source: indexing/ingestion/session_facts_chunker.py:31-34, 205-215, operation/scope/vault_frontmatter.py:26

색인은 v1과 v2를 모두 읽는다.

### X17. Vault 목록은 Graph Home `configs/vaults.yaml`과 `vault-map.json` 두 곳에 있고 명령마다 쓰는 곳이 다르다
- source: operation/scope/catalog_service.py:16-45, operation/scope/vault_catalog.py:29-134, operation/integration/vault_map.py:45-50, 90-93, 189-204

카탈로그는 root가 하나라도 없으면 전체 로드가 실패한다. hook은 `vault-map.json`을 쓴다.

### X18. 모든 Vault를 도는 기존 명령은 `vg session migrate`다
- source: interface/cli/session_commands.py:122-165, interface/composition/adapters/session_migration.py:156-212

`--vault`가 없으면 `vault-map.json`의 Vault를 이름순으로 돈다. 세션마다 한 줄을 바로 출력하고 Vault별 요약을 낸다. `--dry-run`이 있고 실패가 있으면 1로 끝난다.

### X19. worker는 `logs/facts-worker.lock` 비차단 flock으로 하나만 돌고, 이어 하기는 남은 job 파일과 캐시로 된다
- source: interface/composition/adapters/fact_worker.py:140-141, 322-402, interface/cli/concept_commands.py:12-15, 120-122, 155-214

락이 잡혀 있으면 "another worker holds ..."를 출력한다. 별도 체크포인트는 없다. pilot은 락을 잡지 않고 첨부도 쓰지 않는다.
