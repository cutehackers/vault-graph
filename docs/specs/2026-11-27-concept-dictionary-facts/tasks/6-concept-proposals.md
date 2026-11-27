# 6. 새 말을 묶어 개념 페이지 제안 초안을 만든다

## id
6

## title
새 말을 묶어 개념 페이지 제안 초안을 만든다

## goal
두 part 이상에서 나온 새 말을 임베딩으로 묶어 새 개념 `upsert-page`나 별칭 `patch-page` 제안으로 Vault 검토 대기열에 넣을 수 있다. spec §2 Intent 중 "사람이 `vg review`로 인증한다"를 맡는다.

## units
D9, D10, D12, I3, F11, A10

## files
- src/vault_graph/operation/concepts/concept_drafts.py
- src/vault_graph/operation/concepts/concept_proposals.py
- tests/test_concept_proposals.py

## blockers
1, 4

## checks
- tests/test_concept_proposals.py (A10)

## done-when
- [ ] 말을 part 수가 많은 순으로 보며 대표와 코사인 0.85 이상이면 한 묶음으로 본다. 기존 개념 이름이나 별칭과 0.85 이상이면 그 개념의 묶음이 된다. 임베딩은 주입받는 protocol로 쓰고 어댑터를 import하지 않는다.
- [ ] part가 `--min-parts` 미만인 말과 사전 이름과 같은 말은 제안하지 않는다.
- [ ] 새 개념은 `wiki/concepts/<slug>.md` `upsert-page`다. 제목은 가장 많이 나온 말, 별칭은 나머지, `status: seed`, `owner: agent`, 색인 칸 `Concepts`, 근거는 part 경로, slug는 `page_slug`다.
- [ ] 기존 개념과 가까운 묶음은 기존 별칭을 모두 담은 `patch-page`다.
- [ ] 초안마다 `VaultPublishCli.propose`를 한 번 부른다. 검토 경로가 `pending`이면 다시 내지 않고 `rejected`면 그 말들을 거절로 적고 다시 내지 않는다.
- [ ] `sessions attach-facts`를 부르지 않는다.
- [ ] `tests/test_concept_proposals.py`가 A10을 담고 통과한다.
