const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const openDialog = (opts) => window.__TAURI__.dialog.open(opts);
const saveDialog = (opts) => window.__TAURI__.dialog.save(opts);

const SUPPORTED_EXT = [".pdf", ".png", ".jpg", ".jpeg"];
const STRENGTH_LABELS = { mild: "弱", standard: "標準", crisp: "くっきり" };

const state = {
  path: null,
  docInfo: null,
  page: 1,
  viewMode: "split", // "split" | "side"
  showMask: false,
  showDiff: false,
  zoom: "fit", // "fit" | 1 | 2 | 4
  splitRatio: 0.5,
  physWidthPt: 595,
  physHeightPt: 842,
  lastExportPath: null,
  previewSeq: 0,
  exporting: false,
};

const el = (id) => document.getElementById(id);

function setStatus(text) {
  el("status-text").textContent = text;
}

function showError(msg) {
  const banner = el("error-banner");
  if (!msg) {
    banner.hidden = true;
    banner.textContent = "";
  } else {
    banner.hidden = false;
    banner.textContent = String(msg);
  }
}

function isSupportedPath(p) {
  const lower = p.toLowerCase();
  return SUPPORTED_EXT.some((ext) => lower.endsWith(ext));
}

function baseName(p) {
  return p.split(/[\\/]/).pop() || p;
}

function collectSideOptions(prefix) {
  const method = el(`${prefix}-method`).value;
  const modelPath = el(`${prefix}-model-path`).value.trim();
  const dpi = Number(el("opt-dpi").value) || 150;
  const jpegQuality = Number(el("opt-quality").value) || 90;
  return {
    scale: el(`${prefix}-scale`).value,
    method,
    strength: el(`${prefix}-strength`).value,
    modelPath: method === "onnx" ? modelPath : null,
    expectedSha256: null,
    region: el(`${prefix}-region`).value,
    dpi,
    jpegQuality,
    tileSize: 256,
    overlap: 16,
  };
}

function formatSideBadge(side, opts) {
  if (opts.method === "original") {
    return `${side}: 原本 ${opts.scale}`;
  }
  if (opts.method === "classical") {
    const label = STRENGTH_LABELS[opts.strength] ?? "標準";
    return `${side}: 古典 ${opts.scale} (${label})`;
  }
  return `${side}: ONNX ${opts.scale}`;
}

function updateSideBadges(left, right) {
  const leftLabel = formatSideBadge("A", left);
  const rightLabel = formatSideBadge("B", right);
  el("split-left-tag").textContent = leftLabel;
  el("split-right-tag").textContent = rightLabel;
  el("side-left-tag").textContent = leftLabel;
  el("side-right-tag").textContent = rightLabel;
}

function syncModelRows() {
  el("left-model-row").hidden = el("left-method").value !== "onnx";
  el("right-model-row").hidden = el("right-method").value !== "onnx";
  el("left-strength-row").hidden = el("left-method").value !== "classical";
  el("right-strength-row").hidden = el("right-method").value !== "classical";
}

function updateModeButtons() {
  el("mode-split").classList.toggle("active", state.viewMode === "split");
  el("mode-side").classList.toggle("active", state.viewMode === "side");
  el("btn-mask").classList.toggle("active", state.showMask);
  el("btn-diff").classList.toggle("active", state.showDiff);
  el("split-frame").hidden = state.viewMode !== "split";
  el("side-wrap").hidden = state.viewMode !== "side";
  el("split-mask-img").hidden = !state.showMask;
  el("side-mask-img").hidden = !state.showMask;
  el("split-diff-img").hidden = !state.showDiff;
  el("side-diff-img").hidden = !state.showDiff;
}

function applySplitDivider() {
  const pct = Math.max(0, Math.min(1, state.splitRatio)) * 100;
  el("split-after-clip").style.clipPath = `inset(0 0 0 ${pct}%)`;
  el("split-divider").style.left = `${pct}%`;
}

function applyPhysicalFrameSize(anchor = null) {
  const viewport = el("viewer-viewport");
  const prevScrollW = viewport.scrollWidth;
  const prevScrollH = viewport.scrollHeight;
  const hadOverflow =
    prevScrollW > viewport.clientWidth + 2 || prevScrollH > viewport.clientHeight + 2;
  const cx = anchor
    ? anchor.normX
    : hadOverflow
      ? (viewport.scrollLeft + viewport.clientWidth / 2) / Math.max(1, prevScrollW)
      : 0.5;
  const cy = anchor
    ? anchor.normY
    : hadOverflow
      ? (viewport.scrollTop + viewport.clientHeight / 2) / Math.max(1, prevScrollH)
      : 0.5;
  const screenX = anchor ? anchor.screenX : viewport.clientWidth / 2;
  const screenY = anchor ? anchor.screenY : viewport.clientHeight / 2;

  const availW = Math.max(200, viewport.clientWidth - 40);
  const availH = Math.max(200, viewport.clientHeight - 40);
  const aspect = state.physWidthPt / Math.max(1, state.physHeightPt);

  let frameW;
  let frameH;
  if (state.zoom === "fit") {
    const targetW = state.viewMode === "side" ? (availW - 20) / 2 : availW;
    frameW = targetW;
    frameH = frameW / aspect;
    if (frameH > availH) {
      frameH = availH;
      frameW = frameH * aspect;
    }
  } else {
    // Physical page coordinates at 96 CSS px/inch equivalent so 1x and 2x align identically.
    const factor = Number(state.zoom);
    const baseW = (state.physWidthPt * 96) / 72;
    frameW = Math.round(baseW * factor);
    frameH = Math.round(frameW / aspect);
  }

  for (const id of ["split-frame", "side-left-frame", "side-right-frame"]) {
    const node = el(id);
    node.style.width = `${Math.max(40, Math.round(frameW))}px`;
    node.style.height = `${Math.max(40, Math.round(frameH))}px`;
  }
  applySplitDivider();

  if (state.zoom === "fit") {
    viewport.scrollLeft = 0;
    viewport.scrollTop = 0;
  } else {
    viewport.scrollLeft = Math.max(0, Math.round(cx * viewport.scrollWidth - screenX));
    viewport.scrollTop = Math.max(0, Math.round(cy * viewport.scrollHeight - screenY));
  }
}

function updateMetrics(resp) {
  const box = el("metrics");
  box.textContent = "";
  const lines = [
    `物理寸法: ${resp.widthPt.toFixed(1)} x ${resp.heightPt.toFixed(1)} pt`,
    `A: ${resp.left.width}x${resp.left.height} px (${resp.left.elapsedMs} ms)`,
    `B: ${resp.right.width}x${resp.right.height} px (${resp.right.elapsedMs} ms)`,
  ];
  if (resp.right.textPixelRatio !== null && resp.right.textPixelRatio !== undefined) {
    lines.push(`文字領域比率: ${(resp.right.textPixelRatio * 100).toFixed(1)}%`);
  }
  if (resp.diffChangedRatio !== null && resp.diffChangedRatio !== undefined) {
    lines.push(`差分画素比率: ${(resp.diffChangedRatio * 100).toFixed(1)}%`);
  }
  for (const text of lines) {
    const span = document.createElement("span");
    span.textContent = text;
    box.appendChild(span);
  }

  const notice = el("fallback-notice");
  if (resp.right.fallbackTriggered || resp.left.fallbackTriggered) {
    notice.hidden = false;
    notice.textContent = "文字領域が検出されなかったため安全フォールバック（原画像/補間保持）を適用しました。";
  } else {
    notice.hidden = true;
    notice.textContent = "";
  }
}

async function openFile(path) {
  if (!isSupportedPath(path)) {
    showError("PDF・JPEG・PNG ファイルを選択してください。");
    return;
  }
  showError("");
  setStatus("読み込み中...");
  try {
    const info = await invoke("inspect_document", { path });
    state.path = path;
    state.docInfo = info;
    state.page = 1;
    el("file-label").textContent = baseName(path);
    el("page-total").textContent = `/ ${info.page_count}`;
    el("page-input").max = String(info.page_count);
    el("page-input").value = "1";
    el("page-input").disabled = info.page_count <= 1;
    el("btn-prev").disabled = true;
    el("btn-next").disabled = info.page_count <= 1;
    el("btn-export-page").disabled = false;
    el("btn-export-all").disabled = false;
    el("dropzone").hidden = true;
    el("viewer-viewport").hidden = false;
    await refreshPreview();
  } catch (err) {
    showError(err);
    setStatus("読み込みに失敗しました");
  }
}

async function refreshPreview() {
  if (!state.path || !state.docInfo) {
    return;
  }
  const left = collectSideOptions("left");
  const right = collectSideOptions("right");
  if (left.method === "onnx" && !left.modelPath) {
    showError("比較 A の ONNX モデルファイルを参照してください。");
    return;
  }
  if (right.method === "onnx" && !right.modelPath) {
    showError("比較 B の ONNX モデルファイルを参照してください。");
    return;
  }

  const reqId = ++state.previewSeq;
  showError("");
  setStatus(`ページ ${state.page} / ${state.docInfo.page_count} を処理中...`);
  el("btn-prev").disabled = state.page <= 1;
  el("btn-next").disabled = state.page >= state.docInfo.page_count;
  el("page-input").value = String(state.page);

  try {
    const resp = await invoke("render_comparison", {
      req: {
        path: state.path,
        page: state.page,
        left,
        right,
        includeMask: state.showMask,
        includeDiff: state.showDiff,
      },
    });
    if (reqId !== state.previewSeq) {
      return;
    }
    state.physWidthPt = resp.widthPt;
    state.physHeightPt = resp.heightPt;
    el("split-left-img").src = resp.left.dataUrl;
    el("split-right-img").src = resp.right.dataUrl;
    el("side-left-img").src = resp.left.dataUrl;
    el("side-right-img").src = resp.right.dataUrl;
    if (resp.maskDataUrl) {
      el("split-mask-img").src = resp.maskDataUrl;
      el("side-mask-img").src = resp.maskDataUrl;
    }
    if (resp.diffDataUrl) {
      el("split-diff-img").src = resp.diffDataUrl;
      el("side-diff-img").src = resp.diffDataUrl;
    }
    updateSideBadges(left, right);
    applyPhysicalFrameSize();
    updateModeButtons();
    updateMetrics(resp);
    setStatus(`準備完了 (${resp.right.elapsedMs} ms)`);
  } catch (err) {
    if (reqId === state.previewSeq) {
      showError(err);
      setStatus("プレビュー生成に失敗しました");
    }
  }
}

async function runExport(singlePage) {
  if (!state.path || state.exporting) {
    return;
  }
  const right = collectSideOptions("right");
  const defaultPath = await invoke("default_export_path", {
    inputPath: state.path,
    scale: right.scale,
    singlePage: singlePage ?? null,
  });
  const ext = defaultPath.split(".").pop().toLowerCase();
  const target = await saveDialog({
    defaultPath,
    filters: [{ name: ext.toUpperCase(), extensions: [ext] }],
  });
  if (!target) {
    return;
  }

  state.exporting = true;
  showError("");
  el("btn-export-page").disabled = true;
  el("btn-export-all").disabled = true;
  el("btn-cancel").hidden = false;
  el("btn-reveal").hidden = true;
  el("progress-track").hidden = false;
  el("progress-fill").style.width = "0%";
  setStatus("書き出しを開始しています...");

  try {
    const summary = await invoke("export_document", {
      req: {
        inputPath: state.path,
        outputPath: target,
        options: right,
        singlePage: singlePage ?? null,
      },
    });
    state.lastExportPath = summary.output_path;
    el("progress-fill").style.width = "100%";
    el("btn-reveal").hidden = false;
    setStatus(`書き出し完了 (${summary.processed_pages} 頁, ${summary.elapsed_ms} ms)`);
  } catch (err) {
    showError(err);
    setStatus("書き出しを中断または失敗しました");
  } finally {
    state.exporting = false;
    el("btn-export-page").disabled = false;
    el("btn-export-all").disabled = false;
    el("btn-cancel").hidden = true;
  }
}

async function browseModel(prefix) {
  const selected = await openDialog({
    multiple: false,
    filters: [{ name: "ONNX Model", extensions: ["onnx"] }],
  });
  const path = Array.isArray(selected) ? selected[0] : selected;
  if (path) {
    el(`${prefix}-model-path`).value = path;
    await refreshPreview();
  }
}

function wireSplitDragging() {
  const divider = el("split-divider");
  const frame = el("split-frame");
  let dragging = false;

  divider.addEventListener("pointerdown", (ev) => {
    dragging = true;
    try {
      divider.setPointerCapture(ev.pointerId);
    } catch {
      // Synthetic PointerEvents in automated checks may not have an active pointer id.
    }
    ev.stopPropagation();
  });
  window.addEventListener("pointermove", (ev) => {
    if (!dragging) return;
    const rect = frame.getBoundingClientRect();
    state.splitRatio = (ev.clientX - rect.left) / Math.max(1, rect.width);
    applySplitDivider();
  });
  window.addEventListener("pointerup", () => {
    dragging = false;
  });
}

function wirePanning() {
  const viewport = el("viewer-viewport");
  let panning = false;
  let startX = 0;
  let startY = 0;
  let scrollLeft = 0;
  let scrollTop = 0;

  viewport.addEventListener("pointerdown", (ev) => {
    if (ev.target.closest("#split-divider")) return;
    panning = true;
    startX = ev.clientX;
    startY = ev.clientY;
    scrollLeft = viewport.scrollLeft;
    scrollTop = viewport.scrollTop;
    viewport.classList.add("panning");
  });
  window.addEventListener("pointermove", (ev) => {
    if (!panning) return;
    viewport.scrollLeft = scrollLeft - (ev.clientX - startX);
    viewport.scrollTop = scrollTop - (ev.clientY - startY);
  });
  window.addEventListener("pointerup", () => {
    panning = false;
    viewport.classList.remove("panning");
  });
}

async function init() {
  try {
    const version = await invoke("get_app_version");
    el("app-version").textContent = `v${version}`;
  } catch {
    el("app-version").textContent = "v0.1.0";
  }

  el("btn-open").addEventListener("click", async () => {
    const selected = await openDialog({
      multiple: false,
      filters: [{ name: "PDF / 画像", extensions: ["pdf", "png", "jpg", "jpeg"] }],
    });
    const path = Array.isArray(selected) ? selected[0] : selected;
    if (path) await openFile(path);
  });

  el("btn-prev").addEventListener("click", () => {
    if (state.page > 1) {
      state.page -= 1;
      refreshPreview();
    }
  });
  el("btn-next").addEventListener("click", () => {
    if (state.docInfo && state.page < state.docInfo.page_count) {
      state.page += 1;
      refreshPreview();
    }
  });
  el("page-input").addEventListener("change", () => {
    if (!state.docInfo) return;
    const next = Math.max(1, Math.min(state.docInfo.page_count, Number(el("page-input").value) || 1));
    state.page = next;
    refreshPreview();
  });

  el("mode-split").addEventListener("click", () => {
    state.viewMode = "split";
    updateModeButtons();
    applyPhysicalFrameSize();
  });
  el("mode-side").addEventListener("click", () => {
    state.viewMode = "side";
    updateModeButtons();
    applyPhysicalFrameSize();
  });
  el("btn-mask").addEventListener("click", () => {
    state.showMask = !state.showMask;
    updateModeButtons();
    refreshPreview();
  });
  el("btn-diff").addEventListener("click", () => {
    state.showDiff = !state.showDiff;
    updateModeButtons();
    refreshPreview();
  });

  function syncZoomButtons() {
    for (const b of document.querySelectorAll(".zoom-btn")) {
      const target = b.dataset.zoom === "fit" ? "fit" : Number(b.dataset.zoom);
      b.classList.toggle("active", target === state.zoom);
    }
  }

  for (const btn of document.querySelectorAll(".zoom-btn")) {
    btn.addEventListener("click", () => {
      state.zoom = btn.dataset.zoom === "fit" ? "fit" : Number(btn.dataset.zoom);
      syncZoomButtons();
      applyPhysicalFrameSize();
    });
  }

  el("viewer-viewport").addEventListener("dblclick", (ev) => {
    if (ev.target.closest("#split-divider")) return;
    const viewport = el("viewer-viewport");
    const rect = viewport.getBoundingClientRect();
    const screenX = ev.clientX - rect.left;
    const screenY = ev.clientY - rect.top;
    const anchor = {
      normX: (viewport.scrollLeft + screenX) / Math.max(1, viewport.scrollWidth),
      normY: (viewport.scrollTop + screenY) / Math.max(1, viewport.scrollHeight),
      screenX,
      screenY,
    };
    state.zoom = state.zoom === "fit" ? 2 : state.zoom === 2 ? 4 : "fit";
    syncZoomButtons();
    applyPhysicalFrameSize(anchor);
  });

  for (const id of [
    "left-method",
    "left-scale",
    "left-region",
    "left-strength",
    "right-method",
    "right-scale",
    "right-region",
    "right-strength",
    "opt-dpi",
    "opt-quality",
  ]) {
    el(id).addEventListener("change", () => {
      syncModelRows();
      refreshPreview();
    });
  }

  el("left-model-browse").addEventListener("click", () => browseModel("left"));
  el("right-model-browse").addEventListener("click", () => browseModel("right"));
  el("left-model-path").addEventListener("change", () => refreshPreview());
  el("right-model-path").addEventListener("change", () => refreshPreview());

  el("btn-export-page").addEventListener("click", () => runExport(state.page));
  el("btn-export-all").addEventListener("click", () => runExport(null));
  el("btn-cancel").addEventListener("click", async () => {
    await invoke("cancel_export");
    setStatus("キャンセル要求を送信しました...");
  });
  el("btn-reveal").addEventListener("click", async () => {
    if (state.lastExportPath) {
      await invoke("reveal_in_finder", { path: state.lastExportPath });
    }
  });

  window.addEventListener("resize", () => applyPhysicalFrameSize());
  window.addEventListener("keydown", (ev) => {
    if (ev.target.tagName === "INPUT" || ev.target.tagName === "SELECT") return;
    if (ev.key === "ArrowLeft" && state.page > 1) {
      state.page -= 1;
      refreshPreview();
    } else if (ev.key === "ArrowRight" && state.docInfo && state.page < state.docInfo.page_count) {
      state.page += 1;
      refreshPreview();
    }
  });

  wireSplitDragging();
  wirePanning();
  syncModelRows();
  updateModeButtons();

  await listen("tauri://drag-drop", (event) => {
    const paths = event.payload?.paths ?? [];
    const hit = paths.find(isSupportedPath);
    if (hit) openFile(hit);
  });
  await listen("doc-restoration://progress", (event) => {
    const p = event.payload;
    if (!p) return;
    const ratio = p.total_pages > 0 ? Math.round((p.current_page / p.total_pages) * 100) : 0;
    el("progress-fill").style.width = `${ratio}%`;
    setStatus(`[${p.current_page}/${p.total_pages}] ${p.phase}`);
  });
  document.documentElement.dataset.appReady = "true";
}

init();
