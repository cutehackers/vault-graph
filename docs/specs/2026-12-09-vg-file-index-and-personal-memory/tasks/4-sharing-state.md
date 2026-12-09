# 작업 4. find_sharing과 Store::init의 공유 상태 인자

## id

4

## title

find_sharing과 Store::init의 공유 상태 인자

## goal

저장소가 solo mode인지 team mode인지 판정하고, 상태에 맞는 .vg/.gitignore를 쓴다.

## units

D8, D9, F5

## files

- engine/crates/vg-cli/src/sharing.rs
- engine/crates/vg-cli/src/main.rs (mod sharing 추가)
- engine/crates/vg-cli/src/commands.rs
- engine/crates/vg-cli/src/graph.rs
- engine/crates/vg-cli/src/setup.rs (init 호출만 새 인자에 맞춤)
- engine/crates/vg-store/src/store.rs
- engine/crates/vg-build/src/answers.rs
- engine/crates/vg-build/tests/end_to_end.rs
- engine/crates/vg-build/tests/graph.rs
- engine/crates/vg-verify/tests/gate.rs
- engine/crates/vg-cli/tests/sharing.rs (새 파일, .gitignore 부분 테스트까지만)

## blockers

없음

## checks

- engine/crates/vg-cli/tests/sharing.rs
- engine/crates/vg-store/src/store.rs

## done-when

- [ ] git ls-files .vg/ontology 출력이 비면 solo mode이고 있으면 team mode다. git이 없거나 저장소가 아니면 solo mode다.
- [ ] solo mode의 .vg/.gitignore 첫 줄은 *이고, team mode는 개인 파일 일곱 줄이며 남은 * 줄을 지운다.
- [ ] Store::init의 모든 호출부가 새 인자로 컴파일되고 기존 테스트가 통과한다.
