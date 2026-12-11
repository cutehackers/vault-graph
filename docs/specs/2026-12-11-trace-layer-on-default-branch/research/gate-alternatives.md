# spec gate에서 버린 대안

2026-12-11 spec gate에서 사람이 추천안을 고르며 버린 대안과 그 이유. 결정 본문은 spec.html에 있다.

### X18. spec gate에서 버린 대안과 그 이유
- source: spec gate 2026-12-11 (사람의 답)

- 기록을 부르는 곳(D7): hook만(CI와 Claude Code 없는 사람이 기록 못 함), 명령만(잊으면 멈춤, CI 설정 필요), git post-merge hook(서버 merge는 로컬 hook을 부르지 않음, clone마다 설치).
- 저장(D8): 다음 PR에 싣기(기록이 merge 하나만큼 늦고 `merge=union`이 근거 줄을 둘로 만들어 모양 검사가 깨짐), CI 봇 push(main 쓰기 권한 필요, 봇 commit 건너뛰기 규칙 필요, CI 서비스에 묶임). 고른 쪽이 잃는 것: GitHub 화면에서 Trace를 볼 수 없다.
- 검증 통과의 뜻(D9): commit 전체 실패 0 요구(관계없는 Absence 하나가 모든 기록을 막음), `--test-report` 받기(팀원마다 기록이 달라지고 지난 commit에 쓸 수 없음).
- 검사 범위(D10): tip만 보기, 첫 실행을 최근 100개로 줄이기. 둘 다 commit이 "누가 vg를 돌린 때"가 되어 팀원끼리 기록이 다르다.
- 갱신(D11): 처음 기록을 끝까지 두기(리팩터링마다 헛 Drift), 이력을 모두 쌓기("근거 줄 하나" 모양과 맞지 않고 파일이 커짐).
- 모양 검사(D12): 쓰기 전에만(저장된 파일을 확인 못 함), verify에서 경고만(CI가 멈추지 않음).
