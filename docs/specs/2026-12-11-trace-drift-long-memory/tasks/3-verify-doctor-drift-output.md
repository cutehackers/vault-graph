# 3. verify의 Trace 절과 doctor의 Drift 경고

## id

3

## title

verify의 Trace 절과 doctor의 Drift 경고

## goal

vg verify가 Intent 절 뒤에 Drift 줄과 `Trace layer:` 요약 줄을 찍고, vg doctor가 경고 하나로 알린다. 실패 수와 exit code는 그대로다.

## units

D1, D3, D4, D7, I3, I6, F1, F2, F4, F6, A1, A4, A5, A7, A8

## files

- engine/crates/vg-cli/src/gitflow.rs
- engine/crates/vg-cli/src/setup.rs
- engine/crates/vg-cli/src/trace.rs
- engine/crates/vg-cli/tests/verify.rs
- engine/crates/vg-cli/tests/commands.rs

## blockers

1 (웨이브 W2). 구현 전에 7단계가 main에 들어왔는지 보고, vg-cli/src/trace.rs와 vg-store의 Trace 읽기 함수의 이름과 모양을 확인한다. 이 작업은 7단계의 trace.rs에 더하며 새로 만들지 않는다.

## checks

- engine/crates/vg-cli/tests/verify.rs
- engine/crates/vg-cli/tests/commands.rs

## done-when

- [ ] 연결 다섯 가운데 셋의 정의 줄을 고치면 verify는 Drift 줄 셋(탭으로 나눈 네 칸, 기록된 줄, commit 앞 7자리)과 `Trace layer: 5 links, 3 drift, 0 past, 0 unchecked`를 찍고 다른 실패가 없으면 exit 0이다. 파일이 없는 연결의 줄은 `; <file> does not exist`로 끝난다.
- [ ] doctor는 건수와 앞의 3개와 "The links stay"를 경고 하나로 찍고 failed 수는 그대로다.
- [ ] 같은 자리가 지금 다른 줄로 Convergence이면 Drift 줄 끝에 `| now: <줄>`이 붙고, Absence이면 붙지 않는다.
- [ ] 대체된 항목, 사라진 항목, 자리가 바뀐 연결은 Drift 줄 없이 past로 세어지고, at을 고치기 전에는 옛 자리가 Drift 줄로 나온다.
- [ ] 아직 받지 않은 commit과 저장소에 없는 commit의 연결은 unchecked이고 main을 merge하면 판정된다. git 저장소가 아니면 모두 판정한다. 같은 commit은 한 번만 묻는다.
- [ ] Trace 파일이 없으면 verify와 doctor 출력에 Trace와 Drift가 없고, Intent layer 요약 줄은 Trace가 있어도 그대로다. 깨진 Trace 파일은 그 스펙만 판정에서 빠지고, intent 파일이 깨진 스펙의 연결은 unchecked다.
- [ ] verify와 doctor를 돌린 뒤 Trace 폴더의 파일 목록과 내용이 같다는 단언이 시험에 있다.
