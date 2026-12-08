# 3회 구간과 정답 표

추출기를 재는 데 쓰는 구간 열두 개와 정답 표다. 재는 방법은 `../../experiments/README.md`에 있다.

- `passages.md`: 구간 열두 개(P1~P12). 앞의 여섯 개가 한국어, 뒤의 여섯 개가 영어다. `make_pilot.py --round 3 --per-stratum 2`가 연습용 문서에서 고정된 난수로 골랐다.
- `entities_first.csv`, `relations_first.csv`: 정답 표. 관계 표의 A와 B는 같은 구간의 엔티티 번호다.

정답 표는 Gemini가 지침 초안 3으로 초안을 쓰고 사람이 훑어본 것이다. 줄 단위로 검증하지 않았다. 쉼표 때문에 칸이 밀린 두 줄과 목록에 없는 이름 한 줄만 형식을 고쳤다.

지침 초안 4에서 합친 관계 이름(`contains`, `supports`)은 표에 옛 이름으로 남아 있다. 채점할 때 `relation_step.py`가 새 이름으로 바꿔 읽는다.
