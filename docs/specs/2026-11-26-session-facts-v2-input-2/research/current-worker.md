# 지금 사실 작업기가 입력을 만드는 방식

2026-11-26에 a53039c 코드를 읽어 확인했다.

### X1. 작업기는 `/1` 입력에 날짜, 문장, 교환 id만 담아 보낸다
- source: src/vault_graph/interface/composition/adapters/fact_worker.py:537-552, src/vault_graph/interface/composition/adapters/vault_attach_facts_cli.py:25

`_attach`는 `schema`를 `ATTACH_FACTS_INPUT_SCHEMA`(`vault-session-facts-input/1`)로 두고 사실마다 `date`, `text`, `exchange_id`만 넣는다. 입력 JSON은 `<graph-home>/facts/inputs/`에 임시 파일로 쓰고 Vault 명령이 끝나면 지운다.

### X2. 교환 메타에서 id, 시작 시각, `tools=`만 읽고 `files=`는 읽지 않는다
- source: src/vault_graph/interface/composition/adapters/fact_worker.py:100-110, 143-157, 367-429

`_exchanges`는 `## ` 제목 바로 다음 줄의 `<!-- vg:exchange ... -->`에서 `id=`, `started=`, `tools=`만 읽는다. `_Exchange`에는 파일 칸이 없다. `_split_frontmatter`는 frontmatter의 `key: value` 줄을 모두 읽으므로 `cwd`도 읽히지만 `_Part`에는 `session_id`, `sha256`, 교환만 남는다.

### X3. 추출기 답 형식은 정확히 세 키이고 두 추출기가 같이 쓴다
- source: src/vault_graph/interface/composition/adapters/claude_fact_extractor.py:37-76, 89-130, src/vault_graph/interface/composition/adapters/llama_fact_extractor.py:16-20, 51-57

`FACTS_SCHEMA`는 사실마다 `text`, `date`, `exchange_id`만 두고 `additionalProperties`가 false다. `parse_facts_answer`는 키가 정확히 이 셋이 아니면 `FactOutputInvalid`를 낸다. llama-server 추출기는 같은 schema를 `json_schema` strict로 보내고 같은 해석 함수를 쓴다. 프롬프트 `_PROMPT_HEAD`도 하나다.

### X4. 캐시 키에 schema 판이 들어가고 항목에는 문장과 날짜만 있다
- source: src/vault_graph/interface/composition/adapters/fact_cache.py:22-23, 28-32, 46-101

키는 추출기, 모델, `FACT_SCHEMA_VERSION`(지금 1), 교환 문장 sha256의 해시다. 항목의 사실은 `text`, `date`만 담는다. 판 값이 다르면 항목을 읽지 않으므로 판을 올리면 모든 항목이 빗나간다.

### X5. Vault 명령 결과에 따라 작업을 닫거나 남긴다
- source: src/vault_graph/interface/composition/adapters/fact_worker.py:34-41, 564-570, src/vault_graph/interface/composition/adapters/vault_attach_facts_cli.py:32-39, 95-96

`written`, `exists`는 작업을 지운다. `rejected`는 `attach_rejected`로 작업을 닫고 메시지에 Vault 이유 코드만 남긴다. `writer_missing`은 다음 실행까지 남기고, `failed`는 30분 뒤 다시 한다. 결과에는 이유 코드만 있고 Vault의 설명 문장은 없다.

### X6. `ExtractedFact`는 문장, 날짜, 교환 id 세 칸이다
- source: src/vault_graph/interface/composition/adapters/fact_extractor.py:28-34

이 형은 사실 작업기, 두 추출기, 테스트에서만 쓴다. 색인 코드는 쓰지 않는다.
