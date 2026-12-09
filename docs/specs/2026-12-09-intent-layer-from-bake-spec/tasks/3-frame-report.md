# 3. 설계 관계를 frame에 대는 보고 (vg)

## id

3

## title

설계 관계를 frame에 대는 보고 (vg)

## goal

스펙 게이트에서 사람이 frame과 어긋난 설계 관계를 구현 전에 본다. 보고만 하고 막지 않는다.

## units

D2, D9, D16, I2, F5, A3

## design relations

M4, M5 (bake spec show로 읽는다: bake spec show 2026-12-09-intent-layer-from-bake-spec M4 M5)

## files

- engine/crates/vg-verify/src/intent.rs
- engine/crates/vg-verify/src/lib.rs
- engine/crates/vg-verify/tests/intent.rs

## blockers

1

## checks

- engine/crates/vg-verify/tests/intent.rs

## done-when

- [ ] M 블록의 from과 to를 term 이름이나 별칭에 맞춘다(접기 규칙은 찾기와 같다).
- [ ] rel은 대문자 앞에서 낱말을 나눈 뒤 check_against_frame에 넘긴다.
- [ ] 맞음은 개수만 세고 방향 반대, 두 kind 사이 정의 없음, 관계 정의 없음, 확인 못 함을 줄로 낸다.
- [ ] 없는 term과 kind 없는 term은 확인 못 함으로 보고하고 term을 만들지 않는다.
- [ ] vg-verify의 의존에 vg-build와 vg-reason이 없고 모델 호출이 없다.
- [ ] 여섯 가지 설계 관계를 넣은 테스트가 통과한다.
