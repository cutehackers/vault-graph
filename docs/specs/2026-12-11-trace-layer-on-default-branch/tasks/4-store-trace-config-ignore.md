# 4. 저장소의 Trace 파일 읽기와 쓰기, 기록 브랜치 설정, 무시 목록

## id

4

## title

저장소의 Trace 파일 읽기와 쓰기, 기록 브랜치 설정, 무시 목록

## goal

vg-store가 Trace 파일을 lock과 원자적 쓰기로 읽고 쓰고, config.toml에 기록 브랜치 칸을 갖고, team 무시 목록에 ontology/trace/가 든다.

## units

D4, D8, F7, F8, I4, A14

## files

- engine/crates/vg-store/src/trace.rs
- engine/crates/vg-store/src/config.rs
- engine/crates/vg-store/src/store.rs
- engine/crates/vg-store/src/lib.rs
- engine/crates/vg-store/tests/trace.rs
- engine/crates/vg-cli/tests/sharing.rs
- engine/crates/vg-cli/tests/flow.rs

## blockers

1 (웨이브 W2)

## checks

- engine/crates/vg-store/tests/trace.rs
- engine/crates/vg-cli/tests/sharing.rs

## done-when

- [ ] 스펙마다 ontology/trace/<spec-id>.ttl 하나를 .vg/.lock 아래 원자적으로 통째로 쓰고, 연결이 없으면 파일이 없다.
- [ ] lock을 2초 넘게 다른 쪽이 잡으면 쓰지 않고 오류를 돌려주며, 읽을 수 없는 파일은 읽을 수 없다고 알린다.
- [ ] .vg/.gitignore에 ontology/trace/ 줄이 없으면 그 줄만 더하는 함수가 있고 사람이 적은 줄은 그대로다.
- [ ] vg init과 vg share가 쓰는 team 목록에 ontology/trace/가 있고 flow.rs와 sharing.rs의 기대 글이 맞춰진다.
- [ ] .vg/config.toml에 기록 브랜치 칸이 있고 읽고 쓸 수 있다.
