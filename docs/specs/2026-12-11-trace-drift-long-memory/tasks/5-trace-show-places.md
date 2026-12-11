# 5. vg trace show와 vg trace places

## id

5

## title

vg trace show와 vg trace places

## goal

사람과 Claude가 파일이나 항목의 연결과 대체된 이전 설계의 근거 줄을 따라가고, 개념마다 살아 있는 코드 자리를 찾는다. 두 명령 모두 읽기만 한다.

## units

D10, D11, I1, F8, A2, A10, A11

## files

- engine/crates/vg-cli/src/trace.rs
- engine/crates/vg-cli/src/main.rs
- engine/crates/vg-cli/tests/trace.rs

## blockers

3, 4 (웨이브 W3). 3번은 trace.rs의 공용 helper 때문이고 4번은 A2의 hook 단언 때문이다. 구현 전에 7단계가 main에 들어왔는지 보고, vg trace 명령 모듈과 tests/trace.rs와 Store의 Trace 읽기 함수의 이름과 모양을 확인한다. 이 작업은 7단계 파일에 더하며 새로 만들지 않는다. vg-store/src/concepts.rs의 find_concept는 고치지 않고 쓴다. 고칠 일이 생기면 고치지 말고 보고한다.

## checks

- engine/crates/vg-cli/tests/trace.rs
- engine/crates/vg-cli/tests/verify.rs
- engine/crates/vg-cli/tests/hooks.rs

## done-when

- [ ] `vg trace show <파일>`이 그 파일의 연결을 상태(Alive, Drift, Past, Unchecked)와 함께 찍는다.
- [ ] `vg trace show <spec-id>:<block-id>`가 항목의 연결을 찍고 supersedes를 거슬러 이전 항목마다 그때의 근거 줄과 commit을 찍는다. 이전 스펙의 intent 파일이 지워져도 나온다. 대체된 항목을 주면 대체한 항목이 한 줄로 나온다.
- [ ] 연결이 없는 인자는 `no trace links for <인자>` 한 줄과 exit 0이고, 서로 대체하는 두 항목에서도 끝난다. .vg가 없으면 exit 1이다.
- [ ] `vg trace places`가 개념마다 살아 있는 자리만 개념, 자리, 항목, 근거 줄의 네 칸으로 찍고, 어느 개념에도 들지 않는 파일은 unmapped다. 두 번 돌린 출력이 같고 `--json`은 같은 줄 수의 JSON 배열이다.
- [ ] Drift, past, unchecked 연결이 섞인 Trace에서 verify, doctor, trace show, trace places, pre-tool hook을 돌린 뒤 Trace 폴더의 파일 목록과 내용이 같다.
