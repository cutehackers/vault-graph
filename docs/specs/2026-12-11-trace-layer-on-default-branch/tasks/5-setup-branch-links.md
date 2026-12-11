# 5. vg setup --branch와 4단계 연결 관찰의 브랜치 설정

## id

5

## title

vg setup --branch와 4단계 연결 관찰의 브랜치 설정

## goal

기록 브랜치를 한 번 정하면 Trace와 4단계 cache/intent-links가 같은 브랜치를 따르고, 바뀌면 4단계 cache가 다시 만들어진다.

## units

D18, F14, A25

## files

- engine/crates/vg-cli/src/setup.rs
- engine/crates/vg-cli/src/links.rs
- engine/crates/vg-cli/src/main.rs
- engine/crates/vg-cli/tests/links.rs

## blockers

4, 7 (웨이브 W3. 7은 main.rs를 한 웨이브에 둘이 쓰지 않게 하려는 순서다)

## checks

- engine/crates/vg-cli/tests/links.rs

## done-when

- [ ] vg setup --branch release는 config.toml에 release를 쓰고, --branch 없이 돌리면 지금 찾는 순서로 찾은 브랜치를 쓰고 찍는다.
- [ ] find_default_tip은 설정이 있으면 그 브랜치를, 없으면 지금 순서(origin/HEAD, origin/main, origin/master, main, master)를 쓴다.
- [ ] cache/intent-links에 브랜치를 남기고, 설정이 바뀌면 새 브랜치로 처음부터 다시 만든다.
- [ ] release에만 있는 commit이 4단계 연결에 반영된다. (A25의 Trace 쪽 확인은 8번 작업이 맡는다.)
