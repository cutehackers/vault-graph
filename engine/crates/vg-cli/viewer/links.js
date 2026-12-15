const FRAME_NAMES = {
  outside: "스키마에 없음",
  unchecked: "스키마 미확인",
  inside: "스키마에 있음",
  low_priority: "유틸리티 / 공유 (저우선순위)",
};

async function settleNewLink(line, answer) {
  if (isSaving) return;
  isSaving = true;
  try {
    const answered = await request("POST", "/new-links", { answer, pair: line.pair });
    showCorrected(answered, keepSelection());
    showToast(answer === "spec" ? "스펙에 추가로 정했습니다. 초안을 스펙에 더하세요" : "구현 세부로 정했습니다", "되돌리기", () => reopenNewLink(line.pair));
  } catch (error) {
    showToast(`저장하지 못했습니다: ${error.message}`);
  } finally {
    isSaving = false;
  }
}

async function settleNewLinkGroup(group) {
  if (isSaving) return;
  isSaving = true;
  try {
    const answered = await request("POST", "/new-links/group", { frame: group.frame, answer: "detail" });
    showCorrected(answered, keepSelection());
    showToast(`${group.lines.length}건을 구현 세부로 정리했습니다`);
  } catch (error) {
    showToast(`저장하지 못했습니다: ${error.message}`);
  } finally {
    isSaving = false;
  }
}

async function reopenNewLink(pair) {
  if (isSaving) return;
  isSaving = true;
  try {
    const answered = await request("POST", "/new-links/reopen", { pair });
    showCorrected(answered, keepSelection());
    showToast("되돌렸습니다. 다시 목록에 나옵니다");
  } catch (error) {
    showToast(`되돌리지 못했습니다: ${error.message}`);
  } finally {
    isSaving = false;
  }
}

function buildNewLinkActions(line) {
  return buildElement(
    "span",
    { class: "frameActs" },
    buildActionButton("스펙에 추가", "primary", () => settleNewLink(line, "spec")),
    buildActionButton("구현 세부", "", () => settleNewLink(line, "detail")),
  );
}

const buildReopenAction = (pair) => buildElement("span", { class: "frameActs" }, buildActionButton("되돌리기", "", () => reopenNewLink(pair.pair)));

function buildDraftBox(draft) {
  const text = buildElement("textarea", { readonly: true, rows: 2, spellcheck: "false" });
  text.value = draft.text;
  const copy = () => {
    text.select();
    navigator.clipboard.writeText(draft.text).then(() => showToast("초안을 복사했습니다"), () => showToast("초안을 고른 상태로 두었습니다. 직접 복사하세요"));
  };
  return buildElement(
    "div",
    { class: "draft" },
    buildElement("b", {}, `${draft.pair} 초안`),
    text,
    buildElement("div", { class: "sub" }, "이 초안을 지금 변경의 스펙에 더하고 스펙을 다시 import하세요. import된 스펙이 이 쌍을 덮을 때까지 대기로 보입니다."),
    buildActionButton("복사", "", copy),
  );
}

function buildFrameGroup(group, columns, editable) {
  const buildLineRow = (line) =>
    buildElement(
      "tr",
      {},
      [line.pair, line.file, line.evidence, line.reasons.join("; "), editable && buildNewLinkActions(line)]
        .slice(0, columns.length)
        .map((cell) => buildElement("td", { class: "q" }, cell)),
    );
  const concepts = group.concepts || [{ from: "", lines: group.lines }];
  const body = concepts.flatMap((concept) => [
    ...(concept.from ? [buildElement("tr", {}, buildElement("th", { colspan: columns.length }, concept.from))] : []),
    ...concept.lines.map(buildLineRow),
  ]);
  const head = buildElement("tr", {}, columns.map((column) => buildElement("th", {}, column)));
  const bulk = editable && group.lines.length > 0
    ? buildActionButton("이 그룹 모두 구현 세부", "", () => settleNewLinkGroup(group))
    : null;
  return [
    buildElement("h4", { class: "frameTitle" }, FRAME_NAMES[group.frame] || group.frame, buildElement("em", {}, group.lines.length), bulk),
    buildElement("table", {}, buildElement("thead", {}, head), buildElement("tbody", {}, body)),
  ];
}

function renderNewLinks() {
  const found = GRAPH_INPUT.new_links || { checked: false, reason: "이 자료에는 새 연결이 없습니다." };
  const box = findElement("tLinks");
  if (!found.checked) {
    box.replaceChildren(buildElement("h4", { class: "frameTitle" }, "새 연결"), buildElement("div", { class: "more" }, `새 연결을 확인하지 못했습니다: ${found.reason}`));
    return;
  }
  const editable = isEditable() && found.edit;
  const withActions = (columns) => (editable ? [...columns, "정리"] : columns);
  const parts = [];
  if (editable && (found.drafts || []).length) {
    parts.push(buildElement("h4", { class: "frameTitle" }, "스펙에 더할 초안", buildElement("em", {}, found.drafts.length)), ...found.drafts.map(buildDraftBox));
  }
  const groups = found.groups || [];
  if (!groups.length) parts.push(buildElement("h4", { class: "frameTitle" }, "새 연결"), buildElement("div", { class: "more" }, "정리할 새 연결이 없습니다."));
  for (const group of groups) parts.push(...buildFrameGroup(group, withActions(["연결", "파일", "근거 줄", "사유"]), editable));
  const forbidden = found.forbidden || [];
  if (forbidden.length) {
    parts.push(...buildPlainTable("금지된 연결 (스키마 위반)", ["연결", "파일", "근거 줄"], forbidden.map((link) => [link.pair, link.file, link.evidence]), ""));
  }
  const pairRows = (pairs) => pairs.map((pair) => [pair.pair, editable && buildReopenAction(pair)]);
  const reopenColumns = (columns) => (editable ? [...columns, "되돌리기"] : columns);
  parts.push(
    ...buildPlainTable("스펙 수정 대기", reopenColumns(["연결"]), pairRows(found.waiting || []), "스펙 수정을 기다리는 연결이 없습니다."),
    ...buildPlainTable("구현 세부로 정해 숨긴 쌍", reopenColumns(["연결"]), pairRows(found.hidden || []), "숨긴 쌍이 없습니다."),
  );
  if ((found.unmapped || []).length) {
    parts.push(...buildPlainTable("개념 지도에 없는 정한 쌍", ["연결"], found.unmapped.map((pair) => [pair.pair]), ""));
  }
  if (!editable) parts.push(buildElement("div", { class: "more" }, "정리하려면 `vg review open`을 여세요. 터미널에서는 `vg new-links`로 합니다."));
  box.replaceChildren(...parts);
}
