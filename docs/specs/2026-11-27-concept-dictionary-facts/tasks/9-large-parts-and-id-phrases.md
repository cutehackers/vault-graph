# 9. 큰 part를 나눠 추출하고 번호 모양 새 말을 거른다

## id
9

## title
큰 part를 나눠 추출하고 번호 모양 새 말을 거른다

## goal
llama-server 문맥을 넘는 큰 part도 사실을 얻고, 새 개념 말에 티켓·PR 번호 같은 번호가 섞이지 않는다. 2026-11-27 sgp-981-app 시범에서 드러난 두 문제를 푼다.

## units
D15, D16, F14, A16, A17

## files
- src/vault_graph/interface/composition/adapters/fact_worker.py
- src/vault_graph/interface/composition/adapters/claude_fact_extractor.py
- tests/test_fact_worker.py
- tests/test_fact_extractors.py

## blockers
1, 2, 3, 4, 5, 6, 7

## checks
- tests/test_fact_worker.py (A16)
- tests/test_fact_extractors.py (A17)

## done-when
- [ ] 캐시 없는 교환을 문장 글자 수 합 24,000자 이하 묶음으로 나눠 추출하고, 예산보다 긴 교환은 혼자 앞 24,000자만 보낸다.
- [ ] 묶음마다 답을 받는 즉시 캐시에 넣어, 뒤 묶음이 실패해도 앞 묶음은 다음 실행에서 다시 추출하지 않는다.
- [ ] 프롬프트에 번호 규칙 문장이 있고, 번호 모양 `new:` 말은 그 말만 버린다. 후보 이름에는 적용하지 않는다.
- [ ] 두 테스트 파일이 A16, A17을 담고 통과한다.
