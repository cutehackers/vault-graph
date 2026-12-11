# 5. vg verify 셈 줄과 vg diff 요약 절

## id
5

## title
vg verify에 셈 한 줄을, vg diff 요약에 번호 없는 새 연결 절을 더한다

## goal
vg verify가 정한 쌍과 대기 쌍을 Divergence 줄에서 빼고 셈 한 줄을 찍는다. vg diff 요약에 새 연결 절을 더한다. 아무것도 막지 않고 아무 파일도 쓰지 않는다.

## units
D1, D14, D17, I1, I4, O7, A1, A10, A13

## files
- engine/crates/vg-cli/src/gitflow.rs
- engine/crates/vg-cli/tests/verify.rs

## blockers
3

## checks
- engine/crates/vg-cli/tests/verify.rs

## done-when
- [ ] 새 연결 셋이 있어도 답이 없어도, 구현 세부와 스펙에 추가를 기록한 뒤에도 vg verify는 exit 0이고 도구 호출 판정이 같다
- [ ] "New links: 정리할 것 n, 스펙 수정 대기 m, 구현 세부로 숨김 k. vg new-links로 정리한다" 한 줄이 찍히고 셋이 0이면 없다
- [ ] 남은 Divergence 줄은 네 칸 그대로이고 "지도에 없는 정리 판단" 줄이 찍힌다
- [ ] 돌리기 전과 뒤에 .vg 아래 파일과 git status가 같다
- [ ] vg diff에 "New links outside the specs" 절이 번호 없이 무리 줄, 대기 수, 숨긴 수와 함께 있고, vg verify의 요약에는 없다
