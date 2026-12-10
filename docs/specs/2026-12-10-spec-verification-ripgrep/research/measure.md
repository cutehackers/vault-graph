# 지금까지의 스펙으로 잰 것

이 저장소 docs/specs/ 아래 스펙 네 개의 M 블록에서 data-at을 읽었다. 스펙은 2026-12-09-ci-fast-release-reuse, 2026-12-09-intent-layer-from-bake-spec, 2026-12-09-vg-file-index-and-personal-memory, 2026-12-10-file-open-intent다. 가리키는 파일은 commit d392b91의 작업 트리에서 읽었다. 찾기는 REPL의 JavaScript 정규식으로 했다.

### X6. 설계 관계 25개는 모두 at을 가졌고, 줄 범위 자리는 하나도 없다
- source: docs/specs/*/spec.html의 M 블록 25개, data-at을 쉼표로 나눠 셈 (d392b91)

자리는 모두 30개다. #Symbol 자리가 20개, 파일만 적은 자리가 10개, 줄 범위 자리(`path:줄-줄@sha`)가 0개다. 4개 자리는 `bake/`로 시작한다. 이 저장소에 없는 다른 저장소의 파일이다.

### X7. 이 저장소의 #Symbol 자리 18개 중 17개는 정의 키워드 줄에 있고, 1개는 impl 줄에만 있다
- source: 자리 파일마다 `\b(fn|struct|enum|trait|type|const|static|mod|class|def|function|interface|let|var)\s+이름\b` 줄을 찾음 (d392b91)

예: `engine/crates/vg-model/src/intent.rs#SpecExport`는 144줄 `pub struct SpecExport`에서 찾는다. `engine/crates/vg-store/src/intent.rs#Store`는 그 파일에 정의가 없다. 216줄 `impl Store`에만 있다. Store의 정의는 다른 파일에 있다.

### X8. 자리가 둘인 관계 4개는 모두 첫 자리 파일에 뒤 자리 이름이 든 줄이 있다
- source: 자리가 둘 이상인 M 블록 5개에서 첫 자리 파일을 읽고 뒤 자리의 symbol 또는 파일 이름을 찾음 (d392b91)

`.github/workflows/ci.yml` 31줄은 `engine-changed.sh`를 부른다. `.github/workflows/release.yml` 67줄은 `engine-checked.sh`를 부른다. `engine/crates/vg-store/src/intent.rs` 188줄은 `turtle::write_intent_item`을 부른다. `engine/crates/vg-verify/src/intent.rs` 180줄은 `check_against_frame`을 부른다. 다섯째는 bake 저장소의 두 파일이라 읽지 못했다.

### X9. to 개념이 같은 스펙의 다른 관계에서 from인 경우는 25개 중 6개다
- source: 스펙마다 M 블록의 to 값이 같은 스펙의 어느 M 블록 from 값과 같은지 셈 (d392b91)

나머지 19개는 to 개념(예: "Intent 항목", "engine 경로")을 코드 이름으로 바꿀 길이 스펙 안에 없다. to 개념 이름은 한국어이거나 띄어쓰기가 있어 코드에 그대로 나오지 않는다.

### X10. 수용 기준의 check는 테스트 폴더 파일만이 아니라 소스 파일과 xtask도 가리킨다
- source: docs/specs/2026-12-10-file-open-intent/spec.html:429@d392b91, docs/specs/2026-12-10-file-open-intent/spec.html:457@d392b91

4단계 스펙의 측정 기준은 `engine/xtask/src/main.rs`를, 작업 기록 기준은 소스 파일 안 테스트인 `engine/crates/vg-model/src/intent.rs`를 check로 적었다. 파일 경로로 그 파일의 테스트만 고르는 방법은 언어마다 다르다. Rust는 `tests/` 파일이면 target 이름으로, 소스 파일이면 모듈 경로로 고른다.
