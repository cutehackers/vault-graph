# 8. 기록기와 vg trace record

## id

8

## title

기록기와 vg trace record

## goal

vg trace record가 기록 브랜치의 새 first-parent commit을 차례로 검사해 누가 돌려도 바이트까지 같은 Trace 파일을 쓴다.

## units

D1, D3, D5, D6, D7, D9, D10, D11, D12, D13, D14, D17, F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12, F13, F14, F16, I2, I4, I5, I7, A2, A3, A4, A5, A6, A7, A9, A11, A12, A13, A14, A15, A16, A17, A18, A25, A26

## files

- engine/crates/vg-cli/src/trace.rs
- engine/crates/vg-cli/src/main.rs
- engine/crates/vg-cli/tests/trace.rs

## blockers

2, 3, 4, 5, 6, 7 (웨이브 W5)

## checks

- engine/crates/vg-cli/tests/trace.rs
- engine/crates/vg-cli/src/trace.rs (A7의 시험, 파일 안)

## done-when

- [ ] 명령은 기록한 commit 수, 바뀐 연결 수, "근거 줄 없음 n개", 버린 연결을 찍고 --test-report 칸이 없다. 기록 브랜치 없음, 얕은 clone, lock 2초 초과, 이미 기록 중이면 이유를 찍고 exit 1이다.
- [ ] Convergence 연결만 기록한다. 작업 브랜치와 작업 폴더만의 변경, Absence, concept map 줄, 파일만 가리킨 at은 기록하지 않고, 다른 항목이 Absence인 commit에서도 Convergence 연결은 기록된다.
- [ ] 같은 줄이면 처음 commit을 두고, 바뀐 줄은 새 줄과 commit으로 바꾸고, 사라진 구현이나 대체된 항목이나 이름이 바뀐 파일의 옛 연결은 남는다.
- [ ] team은 commit의 intent로, solo는 작업 폴더의 intent로 첫 실행 tip부터 판정하고, 깨진 intent 파일은 그 스펙과 commit만 한 줄로 알리고 건너뛴다.
- [ ] 쓰기 전 모양 검사에서 틀린 연결은 한 줄씩 알리고 버리며 나머지만 쓰고, 위반이 남으면 그 스펙 파일을 옛 내용 그대로 둔다. 읽을 수 없는 Trace 파일은 처음부터 다시 만든다.
- [ ] 기록 브랜치 기록이 다시 쓰이거나 모드나 설정 브랜치가 바뀌면 처음부터 다시 만든다. squash와 rebase merge 뒤에는 기록 브랜치의 hash만 기록된다.
- [ ] 두 clone과 cache를 지운 뒤의 기록이 바이트까지 같고 줄이 바뀐 연결의 IRI는 그대로이며 git status에 Trace가 나오지 않는다.
- [ ] .vg/.gitignore에 trace 줄이 없으면 첫 쓰기 전에 그 줄만 더한다. cache/trace-lock이 잡혀 있으면 상태를 바꾸지 않고 "이미 기록 중"으로 끝난다.
- [ ] 백그라운드 실행은 화면에 아무것도 찍지 않고 결과를 cache/trace-status에 남긴다. main.rs에 trace record 명령을 잇는다.
