# 4. Stop hook과 vg_review settle_new_links

## id
4

## title
Stop hook이 목록을 세션에 한 번 보이고 settle_new_links가 사람의 말을 받는다

## goal
Claude 답의 끝에 목록을 세션에 한 번 보이고, 사람의 한 문장을 vg_review의 settle_new_links로 받는다. 지문이 같으면 다시 계산하지 않는다.

## units
D6, D12, D13, I3, F1, F2, F7, O4, A3, A9

## files
- engine/crates/vg-cli/src/hooks.rs
- engine/crates/vg-cli/src/mcp.rs
- engine/crates/vg-cli/tests/new_links.rs
- engine/docs/schema/ 아래에서 cargo xtask schema(engine/에서)가 바꾸는 파일 (구현자가 바뀐 파일 이름을 여기에 적는다)

## blockers
3

## checks
- engine/crates/vg-cli/tests/new_links.rs

## done-when
- [ ] 첫 Stop은 기록 알림 다음에 제안 목록과 한 글로 목록과 안내를 낸다. 같은 세션의 다음 Stop은 목록을 내지 않는다
- [ ] 지문이 같으면 기록된 지문으로 계산을 건너뛴다
- [ ] git 밖이면 아무것도 내지 않는다. 판단 기록이 깨졌으면 exit 0이고 세션에 한 번 vg doctor를 권한다
- [ ] settle_new_links(words, to_spec, detail)는 보인 목록 없음, 최근 프롬프트에 말 없음, 목록보다 앞선 프롬프트를 거절하고 판단 기록을 바꾸지 않는다
- [ ] 거절 때 vg new-links settle을 알려 주고, 받으면 줄마다 남긴 결과를 돌려준다
- [ ] cargo xtask schema를 다시 돌려 생성 schema가 코드와 맞다
