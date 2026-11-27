# 7. `vg concepts` 명령으로 시범 추출과 개념 제안을 낸다

## id
7

## title
`vg concepts` 명령으로 시범 추출과 개념 제안을 낸다

## goal
사람이 첨부 없이 최근 part를 시범 추출하고 개념 제안을 `vg review`로 볼 수 있다. llama-server가 없으면 claude로 넘어가지 않고 멈춘다. spec §2 Intent 중 "시범 뒤 사람이 인증한다"를 맡는다.

## units
D9, D10, D11, I3, F10, A11

## files
- src/vault_graph/interface/cli/concept_commands.py
- src/vault_graph/interface/cli/main.py
- tests/test_concept_commands.py

## blockers
3, 5, 6

## checks
- tests/test_concept_commands.py (A11)

## done-when
- [ ] `vg concepts propose --vault <이름> [--min-parts 2]`와 `vg concepts pilot --vault <이름> [--parts 20] [--extractor ...]`가 `main.py`에 `concepts`로 등록돼 있다.
- [ ] pilot은 `raw/sessions/` 아래 `vault-session/v2` part 중 `first_turn_at`이 최근인 `--parts`개를 작업기와 같은 추출, 후보, 캐시로 돌린다. `vg facts`가 꺼져 있어도 돈다.
- [ ] pilot은 새 말을 세고 끝나면 `--min-parts 1`로 제안을 낸다.
- [ ] `sessions attach-facts`를 부르지 않는다. Vault에 생기는 파일은 검토 항목뿐이다.
- [ ] `--extractor llama-server`에서 응답이 없으면 claude를 부르지 않고 "llama-server를 켜고 다시 실행" 안내와 함께 1로 끝난다. 끝난 part의 캐시와 새 말 목록은 남는다.
- [ ] `tests/test_concept_commands.py`가 A11을 담고 통과한다.
