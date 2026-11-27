# 2. 교환마다 임베딩으로 가까운 사전 개념 20개를 고른다

## id
2

## title
교환마다 임베딩으로 가까운 사전 개념 20개를 고른다

## goal
추출기에 줄 후보 목록이 LLM 없이 임베딩 순위로만 나온다. 모델은 필요할 때 한 번만 올라간다. spec §2 Intent 중 "후보는 임베딩으로 고른다"를 맡는다.

## units
D4, I4, A2, A3

## files
- src/vault_graph/interface/composition/adapters/concept_candidates.py
- tests/test_concept_candidates.py

## blockers
1

## checks
- tests/test_concept_candidates.py (A2의 후보 쪽, A3의 후보 쪽)

## done-when
- [ ] `ConceptCandidates.nearest(texts, limit=20)`가 교환마다 후보 튜플을 돌려준다.
- [ ] `embedding.json`의 모델을 `local_files_only=True`, `cpu_mem_arena=False`로 만들고 처음 쓸 때 한 번만 올린다.
- [ ] 이름과 별칭 중 가장 높은 코사인으로 20개를 고르고 query는 `extractor_text` 앞 2000자다. 사전이 20개 이하면 모두 준다.
- [ ] 이름 벡터는 실행마다 만들고 파일로 두지 않는다. Graph Home을 지우고 다시 골라도 후보가 같다.
- [ ] 추출기 모듈을 import하지 않고 LLM을 부르지 않는다.
- [ ] `tests/test_concept_candidates.py`가 A2의 후보 쪽과 A3의 후보 쪽을 담고 통과한다.
