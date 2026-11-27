# 지금 코드가 제목·별칭·추출·검토를 다루는 방식

2026-11-27에 07ca315 코드를 읽어 확인했다. 경로는 `src/vault_graph/` 아래다.

### X1. 추출기는 part마다 한 번 불리고, 캐시에 없는 교환을 한 프롬프트에 모두 넣는다
- source: src/vault_graph/interface/composition/adapters/fact_worker.py:356-374, 494-560, src/vault_graph/interface/composition/adapters/claude_fact_extractor.py:92-95

`_facts_for_part`가 교환마다 캐시를 보고, 빗나간 교환만 모아 `_extract`를 한 번 부른다. `build_facts_prompt`는 `_PROMPT_HEAD` 뒤에 교환 목록 `[{exchange_id, date, text}]`를 JSON 하나로 붙인다. 교환별 프롬프트는 없다.

### X2. 답 schema는 모듈 상수이고 두 추출기가 같이 쓴다
- source: src/vault_graph/interface/composition/adapters/claude_fact_extractor.py:38-58, 98-142, src/vault_graph/interface/composition/adapters/llama_fact_extractor.py:16-20, 51-64

`FACTS_SCHEMA`는 호출마다 만들지 않는다. 사실 항목은 `text`, `date`, `exchange_id`, `kind`를 필수로 두고 `additionalProperties: false`다. `_check_fact`는 키가 정확히 이 넷이어야 한다. llama-server에는 `/v1/chat/completions`로 `json_schema` strict, temperature 0을 보내고, claude에는 `--json-schema`로 같은 schema를 준다.

### X3. 캐시 키는 추출기, 모델, schema 판(2), 교환 원문 sha256이고 항목은 문장·날짜·종류만 담는다
- source: src/vault_graph/interface/composition/adapters/fact_cache.py:25, 43, 73-90, 105-109

판을 올리면 모든 항목이 빗나간다. 프롬프트에 넣는 다른 재료(예: 후보 개념 목록)는 지금 키에 들어가지 않는다.

### X4. 기본 임베딩 모델은 arctic-m이고 사실 작업기는 임베딩 모델을 올리지 않는다
- source: src/vault_graph/interface/composition/adapters/text_embeddings.py:60-108, 145-152, 236-243, src/vault_graph/interface/composition/local_index_service_factory.py:267-272, 471

`DEFAULT_EMBEDDING_PRESET = "arctic-m"`(768차원, query 접두어 `query: `). `embed`는 문장 목록을, `embed_query`는 한 문장을 임베딩한다. 벡터는 Chroma(`vector/chroma`)에 있다. `fact_*.py`, `llama_*.py`는 임베딩을 import하지 않는다. 짧은 문장 임베딩 비용은 잰 적이 없다.

### X5. 사실 작업기는 hook이 띄우는 분리 프로세스이고 시간·메모리 제한이 없다
- source: src/vault_graph/interface/cli/hook_commands.py:485-527, src/vault_graph/interface/composition/adapters/fact_worker.py:109-111, 224-266, 326-353, src/vault_graph/operation/scope/facts_settings.py:32-35, 62-127

`vg hook capture`가 job을 넣고 `start_fact_worker`가 `vg facts worker`를 따로 띄운다. 큐가 빌 때까지 돈다. 호출 시간 제한은 llama 900초, claude 600초다. 설정은 `<graph-home>/configs/facts.json`이고, 파일이 없으면 켜짐·`auto`, 깨지면 꺼짐이다.

### X6. 제목과 `aliases`는 색인 네 곳에서 쓰인다
- source: src/vault_graph/storage/local/sqlite_keyword_index.py:21-56, 301-308, 557, src/vault_graph/indexing/ingestion/wiki_page_chunker.py:87, 134, src/vault_graph/retrieval/search/candidate_ranking.py:172-186, src/vault_graph/indexing/extraction/entity_extractor.py:87-127, src/vault_graph/storage/local/sqlite_graph_store.py:61-77, 1405-1410

FTS5 `keyword_chunks`의 `title`, `aliases` 칸(bm25 가중치 10), 페이지 카드 조각, 검색 재순위의 제목·별칭 일치, 그래프 `graph_entities.aliases_json`이다. frontmatter 전체는 `documents.frontmatter_json`에 있다.

### X7. "개념 사전"이나 "답 가능성"이라는 코드는 없다. 그래프에 `Concept` 엔터티 종류는 있다
- source: src/vault_graph/indexing/extraction/entity_extractor.py:134-212, src/vault_graph/retrieval/graph/graph_resource_service.py:86-101, src/vault_graph/interface/mcp/mcp_resources.py:302

`Concept` 엔터티는 제목 줄, frontmatter tags, 풀리지 않은 링크, `revisit_when`에서 만든다. MCP 자원 `vault://{vault_id}/concepts/{name}`은 이름이나 별칭으로 찾는다.

### X8. `vg review`는 Vault 검토 대기열의 `memory-proposal`만 다루고 수락은 Vault 명령에 맡긴다
- source: src/vault_graph/interface/cli/review_commands.py:133-306, src/vault_graph/interface/composition/adapters/vault_review_queue.py:19-50, src/vault_graph/interface/composition/adapters/vault_review_cli.py:66-90, src/vault_graph/interface/composition/adapters/vault_publish_cli.py:61, src/vault_graph/operation/memory/memory_drafts.py:40-65

연결된 Vault의 `scratch/review/*.md` 중 `type: memory-proposal`을 읽는다. 수락은 `tools/wiki/cli.py review resolve <path> --status accepted`를 부른다. 제안은 `review propose --draft <draft.json>`으로 만들고, `remember` 추론 제안은 `wiki/{decisions|systems|projects}/<slug>.md` `upsert-page` draft다.

### X9. 사실 파일 색인은 v2 `concepts` 하위 줄을 읽어 키워드 메타에 넣는다
- source: src/vault_graph/indexing/ingestion/session_facts_chunker.py:54-69, 84-99, 169-173, 237-254

`SessionFact.concepts`로 읽고 `keyword_metadata`(FTS `frontmatter` 칸)에 넣는다. 조각 본문, 임베딩, 그래프 엔터티에는 넣지 않는다.

### X10. 편집할 수 있는 설정 파일은 `<graph-home>/configs/`에 둔다
- source: src/vault_graph/operation/scope/catalog_service.py:20-29, src/vault_graph/operation/scope/facts_settings.py:62-111, src/vault_graph/operation/scope/graph_home.py:18, 85-99

`facts.json`, `dream.json`, `embedding.json`처럼 판이 붙은 JSON이다. 다시 만들 수 있는 색인은 `projections/` 세대에 둔다.

### X18. job은 Vault root를 알고, 캐시 키는 교환 원문을 쓰지만 추출기는 줄인 문장을 본다
- source: src/vault_graph/interface/composition/adapters/fact_queue.py:39-49, src/vault_graph/interface/composition/adapters/fact_worker.py:189-198, 458-486, 494-533, 604-632

2026-11-27에 72ca3b1을 읽었다. `FactJob`은 `vault_root: Path`와 비어 있을 수 있는 `vault` 이름을 담는다. `_facts_for_part`는 `exchange.text` 전체의 sha256으로 캐시를 찾고, `_extract`는 `extractor_text`로 도구 호출 줄을 뺀 문장을 추출기에 넘긴다. 한 실행 동안 추출기와 Vault별 상태를 들고 다니는 객체는 `_Extraction`이다. `/2` 사실은 `_input_v2`가 만들고 지금은 `concepts`를 넣지 않는다.

### X19. 임베딩 설정은 메모리 arena를 켠 채로 만들고, 모델은 처음 쓸 때 올린다
- source: src/vault_graph/interface/composition/adapters/text_embeddings.py:60-82, 118-131, 145-164, 236-243

`text_embeddings_for`는 `cpu_mem_arena`를 넘기지 않아 기본값 `True`가 된다. `research/vault-data.md`의 2026-11-27 측정은 `False`로 했다. `embedding_lazy_load` 기본값이 `True`라서 `embed`를 처음 부를 때 모델을 올린다. `local_files_only=True`면 받아 둔 모델이 없을 때 내려받지 않는다. e5-small 프리셋(384차원, 약 135MB)도 등록돼 있다. 문서 임베딩에는 문서 접두어, `embed_query`에는 `query: ` 접두어가 붙는다.
