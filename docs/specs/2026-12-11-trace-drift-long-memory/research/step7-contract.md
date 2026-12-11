# 7단계가 8단계에 주는 계약

7단계 스펙은 아직 merge되지 않았다. 다른 worktree(`.claude/worktrees/jolly-nobel-421648`)의 `docs/specs/2026-12-11-trace-layer-on-default-branch/spec.html`을 읽기만 했다. 같은 worktree의 commit되지 않은 코드도 읽기만 했다. 아래 사실은 모두 [가정] 7단계가 그 스펙대로 들어온다는 전제에 선다.

### X1. Trace 연결은 다섯 칸을 가지고 스펙마다 파일 하나에 있다
- source: 7단계 스펙 4절 표와 5절, 7단계 worktree의 engine/crates/vg-model/src/trace.rs (commit 전) (7단계 스펙의 불변 조건 1번, 결정 4번)

파일은 `.vg/ontology/trace/<spec-id>.ttl`이다. 연결 하나는 `vg:traces`(Intent 항목 IRI), `vg:place`(검사가 본 자리), `vg:inFile`(저장소 상대 경로), `vg:evidenceLine`, `vg:atCommit`(40자리)을 하나씩 가진다. 코드에서는 `TraceLink`의 `item`, `place`, `file`, `evidence_line`, `commit`이다.

### X2. 근거 줄은 기록된 commit의 파일에서 앞뒤 공백만 뗀 한 줄이다
- source: 7단계 스펙 4절, 7단계 worktree의 engine/crates/vg-verify/src/intent_check.rs와 invariant_check.rs (commit 전) (7단계 스펙의 불변 조건 3번, 결정 2번)

줄 번호는 없다. 덧붙인 말도 없다. 정의 줄, 첫 시험 줄, import 줄 가운데 하나다. 7단계 코드는 `lines().nth(n)`에 `str::trim`을 써서 이 줄을 만든다.

### X3. 연결의 열쇠는 항목, 자리, 파일이고 기록기는 연결을 지우지 않는다
- source: 7단계 스펙 5절 (7단계 스펙의 결정 5번, 결정 11번, 불변 조건 5번)

같은 열쇠가 다른 줄로 다시 Convergence이면 기록기가 줄과 commit을 바꾼다. Convergence가 아니면 그대로 둔다. 그래서 기록 브랜치에서 구현이 사라진 연결은 옛 줄과 옛 commit으로 남는다.

### X4. 대체되거나 지워진 항목의 연결과 이름이 바뀐 파일의 옛 연결은 남고, 보이는 방법은 8단계에 맡겼다
- source: 7단계 스펙 6절 (7단계 스펙의 경계 동작 10번, 경계 동작 13번)

7단계는 "이것을 어떻게 보일지는 8단계가 정한다"와 "옛 파일의 근거 줄이 사라진 것은 8단계 Drift가 알린다"고 적었다.

### X5. Trace는 commit하지 않고 기록 브랜치의 first-parent commit에서만 만든다
- source: 7단계 스펙 4절, 5절 (7단계 스펙의 불변 조건 2번, 결정 8번, 결정 17번, 결정 19번)

Trace 파일은 사람마다 자기 clone에서 만든다. 얕은 clone에서는 기록하지 않는다. session-start가 기록기를 백그라운드로 띄우므로 기록이 끝나기 전에는 Trace가 낡아 있다. 연결의 commit은 작업 브랜치가 아직 받지 않은 기록 브랜치 commit일 수 있다.

### X6. Trace를 손으로 고치는 명령은 없고, 모양이 깨진 Trace는 verify가 실패로 센다
- source: 7단계 스펙 3절, 5절, 6절 (7단계 스펙의 결정 12번, 경계 동작 6번)

`vg verify`는 `Broken trace` 줄을 찍고 exit 1이다. `vg doctor`도 같은 문제를 알린다. 사람이 연결을 직접 지우거나 고치는 길은 없다.

### X7. 파일만 가리킨 at은 근거 줄이 없어 기록되지 않는다
- source: 7단계 스펙 5절 (7단계 스펙의 결정 3번)

`at: src/a.rs` 같은 자리에는 Trace 연결이 없다. 그래서 그 자리에는 Drift도 없다.

### X8. 7단계 코드에는 Trace 읽기 함수가 있고, vg trace 명령 모듈은 아직 없다
- source: 7단계 worktree의 engine/crates/vg-store/src/trace.rs, engine/crates/vg-cli/src/trace_status.rs (commit 전), 7단계 스펙 4절 (7단계 스펙의 결정 7번)

`Store::list_trace_files`, `Store::read_trace_file`, `read_trace_text`가 있다. 깨진 파일은 오류를 돌려준다. 7단계 스펙은 `vg trace record`와 `vg trace status`를 `engine/crates/vg-cli/src/trace.rs`에 둔다고 했다. 2026-12-11에 그 파일은 아직 없었다.
