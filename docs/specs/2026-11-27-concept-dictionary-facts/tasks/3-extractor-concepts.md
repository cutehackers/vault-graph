# 3. 추출기가 후보를 받아 개념을 답하고 틀린 개념만 거른다

## id
3

## title
추출기가 후보를 받아 개념을 답하고 틀린 개념만 거른다

## goal
claude와 llama-server 두 추출기가 교환마다 후보를 보고 사실마다 개념을 답한다. 규칙에 맞지 않는 말은 그 말만 빠지고 사실은 남는다. spec §2 Intent 중 "후보를 고르거나 `new:`로 제안한다"를 맡는다.

## units
D5, D6, I1, F3, F4, F5, A5, A6

## files
- src/vault_graph/interface/composition/adapters/fact_extractor.py
- src/vault_graph/interface/composition/adapters/claude_fact_extractor.py
- src/vault_graph/interface/composition/adapters/llama_fact_extractor.py
- tests/test_fact_extractors.py

## blockers
1

## checks
- tests/test_fact_extractors.py (A5, A6)

## done-when
- [ ] `FactExchange.candidates`, `ExtractedFact.concepts`, `MAX_CONCEPTS = 8`이 있다.
- [ ] `FACTS_SCHEMA` 상수를 `facts_schema(candidates)`로 바꾼다. `concepts`는 필수, 최대 8개이고 각 항목은 후보 `enum`과 `^new:` 패턴의 `anyOf`다. 후보가 없으면 패턴만 있다. claude 명령 줄과 llama 요청이 호출마다 schema를 만든다.
- [ ] `build_facts_prompt`가 교환 JSON에 `candidates`를 넣고 프롬프트 규칙(후보 철자 그대로, 없을 때만 `new:`, 교환의 언어)을 담는다.
- [ ] `parse_facts_answer`가 `concepts`가 없거나 목록이 아니면 `FactOutputInvalid`를 낸다.
- [ ] 목록 안의 말은 하나씩 본다. 이 호출 후보에도 없고 `new:`도 아닌 말, 접두어를 뗀 뒤 `valid_concept`에 맞지 않는 말은 버린다. 다른 교환의 후보 이름은 받는다. 대소문자만 다른 중복은 처음 것만 남기고 최대 8개다.
- [ ] 두 추출기의 기존 사실 필드(`text`, `date`, `exchange_id`, `kind`) 동작은 그대로다.
- [ ] `tests/test_fact_extractors.py`가 A5, A6을 담고 통과한다.
