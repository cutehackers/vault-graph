# 8. 전체 검증, 임시 Vault 수락 확인, sgp-981-app 시범, 릴리즈와 PR 부재를 확인한다

## id
8

## title
전체 검증, 임시 Vault 수락 확인, sgp-981-app 시범, 릴리즈와 PR 부재를 확인한다

## goal
코드로 검증할 수 없는 부분(실제 Vault 수락, llama-server 시범, 저장소 전체 검증, 릴리즈와 PR 없음)이 통과함을 증거로 남긴다. spec §2 Intent의 "backfill 전에 끝나야 한다"를 닫는다.

## units
D13, F12, A12, A13, A14, A15

## files
없음 (코드와 테스트는 쓰지 않는다)

## blockers
1, 2, 3, 4, 5, 6, 7

## checks
- 수동: 저장소의 전체 검증(lint, type check, 전체 테스트)을 실행한다 (A13)
- 수동: vault-builder main 도구를 넣은 임시 Vault에서 `vg concepts propose`를 돌린 뒤 `vg review list`와 `vg review accept`를 실행한다 (A12)
- 수동: llama-server를 켜고 `vg concepts pilot --vault sgp-981-app --extractor llama-server`를 실행한다 (A14)
- 수동: 작업이 끝난 뒤 새 버전 태그, 새 branch, 이 branch의 PR이 없는지 본다 (A15)

## done-when
- [ ] lint, type check, 전체 테스트가 모두 통과한다 (A13).
- [ ] 목록에 개념 제안이 나오고, 수락하면 `wiki/concepts/<slug>.md`가 `aliases`와 함께 생기며 색인 `## Concepts`에 줄이 붙는다. 별칭 제안을 낸 뒤 그 페이지를 손으로 고치고 수락하면 `target-changed` 안내가 나온다 (A12, F12).
- [ ] claude를 부르지 않고 20 part를 추출했다. Vault git status에는 `scratch/review/` 항목만 새로 생겼다. 최대 RSS, 걸린 시간, 묶음별 말 목록을 적었다 (A14).
- [ ] 현재 branch `feat/jh/memory-followups`에 commit만 했고 새 버전 태그, 새 branch, PR이 없다 (A15, D13).
