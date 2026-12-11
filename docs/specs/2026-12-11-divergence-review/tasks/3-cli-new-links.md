# 3. vg-cli 새 연결 모듈과 vg new-links 명령

## id
3

## title
git 계산, 보인 목록 기억, vg new-links, settle, reopen을 만든다

## goal
git으로 새 연결을 계산하고 번호 목록을 cache/new-links.json에 기억하며, 터미널에서 vg new-links, settle, reopen으로 정리하고 되돌린다. 다섯 자리가 같이 쓸 공용 함수를 만든다.

## units
D7, D11, D16, D20, F3, F4, F5, F6, F10, I5, O5, O6, A5, A6, A8, A12

## files
- engine/crates/vg-cli/src/new_links.rs
- engine/crates/vg-cli/src/gitflow.rs
- engine/crates/vg-cli/src/main.rs
- engine/crates/vg-cli/tests/new_links.rs

## blockers
1, 2

## checks
- engine/crates/vg-cli/tests/new_links.rs

## done-when
- [ ] vg new-links가 번호 목록을 보이고 보인 쌍, 시각, 지문을 cache/new-links.json에 쓴다
- [ ] settle --spec 1 --detail 2,3 과 --detail rest 가 by terminal 판단을 쓴다. 없는 번호나 한 번호가 두 선택에 있으면 아무것도 쓰지 않고 거절한다
- [ ] 보인 뒤 생긴 연결은 정리되지 않고, 보인 뒤 사라진 쌍은 기록되며 "지금은 새 연결 아님"이 붙는다
- [ ] 스펙에 추가는 from, to, at 초안을 내고(rel은 관계 정의가 하나일 때만) 대기 줄로 남는다. 같은 spec id로 M 블록을 더해 vg intent import 하면 대기와 Divergence 줄이 사라진다. 스펙 없는 변경에서도 초안이 나온다
- [ ] reopen은 undo를 쓰고, 정한 판단이 없는 쌍은 까닭만 말하고 아무것도 쓰지 않는다
- [ ] 환불을 반환으로 바꾸면 "반환 -> 결제"가 다시 나오고 "지도에 없는 정리 판단: 환불 -> 결제" 한 줄이 나온다
- [ ] git 밖이거나 기준 commit이 없으면 목록 없이 New links not checked 까닭 한 줄이다
