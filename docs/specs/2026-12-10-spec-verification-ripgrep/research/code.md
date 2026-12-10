# vg 코드가 지금 가진 것

모든 참조는 이 저장소 commit d392b91에서 읽었다. 읽기만 했다.

### X1. vg verify는 ontology 점검과 규칙 변경 요약만 하고, 실패가 있으면 1로 끝난다
- source: engine/crates/vg-cli/src/gitflow.rs:223-236@d392b91, engine/crates/vg-cli/src/main.rs:76-83@d392b91, engine/ARCHITECTURE.md:260@d392b91, engine/docs/adopting.md:97-113@d392b91

`verify`는 `check_ontology`로 실패와 경고를 센다. 실패가 없으면 `vg diff`와 같은 요약을 찍는다. 실패가 하나라도 있으면 오류로 끝나고 exit code는 1이다. Intent layer는 읽지 않는다. 다른 저장소의 CI가 `vg verify --base`를 부르는 예시가 adopting.md에 있다. 그 예시는 `.vg/` 아래 파일이 바뀐 pull request에서만 돈다(adopting.md:103).

### X2. vg verify의 비교 기준은 origin/main, origin/master, main, master 순서의 merge-base다
- source: engine/crates/vg-cli/src/gitflow.rs:12-32@d392b91, engine/crates/vg-cli/src/links.rs:12-18@d392b91

`--base`가 없으면 HEAD와 위 이름들의 merge-base를 쓴다. 하나도 없으면 HEAD를 쓴다. 4단계의 관찰한 연결은 origin/HEAD를 먼저 본다. 두 목록은 다르다. git은 `run_git`이 외부 git 프로세스로 부른다.

### X3. intent 파일은 at, 링크 필드, 나머지 필드를 다르게 저장한다
- source: engine/crates/vg-model/src/turtle.rs:246-297@d392b91

at은 쉼표로 나눠 자리마다 `vg:at` 한 줄이 된다. basis, depends, covers, decides, replaces는 다른 항목을 가리키는 링크가 된다. check, from, rel, to, by 같은 나머지 필드는 `vg:fields` 목록에 이름과 값으로 들어간다.

### X4. Intent layer 읽기는 at과 대체 링크만 꺼낸다
- source: engine/crates/vg-store/src/intent.rs:25-34@d392b91, engine/crates/vg-store/src/intent.rs:72-157@d392b91, engine/crates/vg-store/src/intent.rs:242-251@d392b91

`IntentEntry`는 ID, 스펙, 블록 ID, 종류, 제목, at, 대체 대상만 가진다. covers 링크는 읽은 뒤 버린다. `vg:fields` 목록은 이름 없는 노드라 건너뛴다. 그래서 수용 기준의 check와 covers를 쓰려면 읽기를 넓혀야 한다. 깨진 intent 파일은 건너뛰고 오류 글을 `broken`에 남긴다.

### X5. vg-verify에는 ripgrep crate가 없고 regex는 이미 있다
- source: engine/crates/vg-verify/Cargo.toml:12-20@d392b91, engine/Cargo.toml:39@d392b91, engine/deny.toml:6-18@d392b91

vg-verify는 vg-model, vg-store, regex, rudof_rdf, serde, serde_json, shacl, thiserror에 기댄다. engine/Cargo.lock에는 ignore, grep, grep-regex, grep-searcher가 없다. regex 1.13.2, regex-automata, memchr는 있다. 라이선스 허용 목록은 MIT, Apache-2.0, BSD, ISC, Zlib, MPL-2.0 등이다. Unlicense는 목록에 없다.
