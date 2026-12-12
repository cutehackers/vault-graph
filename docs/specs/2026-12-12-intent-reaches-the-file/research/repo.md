# 이 저장소의 상태: 개념 지도, Trace, intent 파일, 배포, CI

기준 commit은 76f5308이다.

### X12. 개념 지도를 넣으면 Stop hook이 term과 맞지 않는 개념 35줄을 묻는다
- source: brief X-l (리뷰 발견 6). 개념 지도 35줄을 넣은 복제본에서 Stop hook 실행.

출력은 `decision: block`과 함께 온다. 지도가 없으면 묻지 않는다.

### X13. Trace 연결 63개에는 결정이 없고, intent 파일은 team 모드에서 commit되며 work 기록을 담는다
- source: brief X-m. engine/crates/vg-store/src/intent.rs:42-55@76f5308 (`WorkEntry`, `IntentLayer.work`). engine/docs/decisions/0071-trace-layer-on-the-configured-branch.md.

Trace 연결은 그 시점 verify의 "근거 줄 있는 Convergence"와 같다. Trace는 commit하지 않는다(결정 0071). Trace는 역사에서 다시 만들 수 있다.

### X14. Intent 항목에는 by와 basis 같은 칸, 대체 관계, 출처 자리가 있다
- source: engine/crates/vg-store/src/intent.rs:28-40@76f5308 (`IntentEntry`). brief X-n.

칸은 `iri, spec, block, kind, title, places, supersedes, covers, checks, fields`다. intent 파일에는 블록의 출처 자리(스펙 파일과 줄)도 들어 있다.

### X15. 이 저장소에는 commit된 .vg가 없고, PATH의 vg는 0.1.0이다
- source: brief X-o

0.1.0 배포판에는 1~8단계가 없다. 버전은 사람이 정한다. agent는 tag하지 않는다.

### X20. cargo xtask ci는 주석, 이름, fmt, clippy, test, deny, schema를 차례로 돌린다
- source: engine/xtask/src/main.rs:32-50@76f5308 (`run_ci`)

빌드한 `vg`로 이 저장소를 검사하는 단계는 없다. `cargo xtask measure`는 빌드한 `vg`를 받아 hook 시간을 잰다(같은 파일 292행 `measure_file_open`).
