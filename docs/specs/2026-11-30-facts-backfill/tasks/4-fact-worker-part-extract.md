# 4. fact_worker에서 part 하나를 추출하는 함수를 꺼낸다

## id
4

## title
fact_worker에서 part 하나를 추출하는 함수를 꺼낸다

## goal
backfill이 작업기와 같은 part 읽기, 개념 후보, 캐시, 묶음 추출 경로를 그대로 부를 수 있다. 작업기 동작은 바뀌지 않는다. D4의 "같은 경로"를 가능하게 하는 선행 리팩터다. A12가 확인할 "작업기 동작 그대로"를 지킨다.

## units
D4

## files
- src/vault_graph/interface/composition/adapters/fact_worker.py
- tests/test_fact_worker_part.py

## blockers
없음

## checks
- tests/test_fact_worker_part.py
- tests/test_fact_worker.py

## done-when
- [ ] part 하나를 읽어 추출까지 하는 함수를 작업기 밖에서 부를 수 있고, 추출기와 attach를 주입받는다.
- [ ] 묶음 호출 전에 멈출지 묻는 인자를 받는다. 참이면 새 호출 없이 중단 결과를 돌려주고 끝난 묶음은 캐시에 남는다.
- [ ] 사실이 없으면 첨부 없이 `no_facts`, part를 못 읽으면 `unreadable`을 돌려준다.
- [ ] hook 작업기 경로의 동작, 캐시 키, `/1` 재전송은 그대로이고 `tests/test_fact_worker.py`는 한 줄도 바뀌지 않은 채 통과한다.
- [ ] `tests/test_fact_worker_part.py`가 통과한다.
