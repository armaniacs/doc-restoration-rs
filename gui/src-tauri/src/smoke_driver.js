(async () => {
  const { invoke } = window.__TAURI__.core;
  const { listen } = window.__TAURI__.event;
  const checks = [];
  const t0 = performance.now();

  const el = (id) => document.getElementById(id);
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const raf = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));

  async function waitFor(label, predicate, timeoutMs = 15000, intervalMs = 40) {
    const start = performance.now();
    while (performance.now() - start < timeoutMs) {
      const value = predicate();
      if (value) return value;
      await sleep(intervalMs);
    }
    throw new Error(`timeout waiting for: ${label}`);
  }

  function isVisible(node) {
    if (!node || node.hidden) return false;
    return getComputedStyle(node).display !== "none";
  }

  function assert(cond, msg) {
    if (!cond) throw new Error(msg);
  }

  async function runCheck(name, fn) {
    const start = performance.now();
    try {
      const detail = (await fn()) ?? "ok";
      checks.push({
        name,
        passed: true,
        detail: String(detail),
        elapsedMs: Math.round(performance.now() - start),
      });
    } catch (err) {
      checks.push({
        name,
        passed: false,
        detail: String(err?.message ?? err),
        elapsedMs: Math.round(performance.now() - start),
      });
    }
  }

  function setSelect(id, value) {
    const node = el(id);
    node.value = value;
    node.dispatchEvent(new Event("change", { bubbles: true }));
  }

  let cfg = null;
  try {
    await waitFor("appReady", () => document.documentElement.dataset.appReady === "true", 10000);
    cfg = await invoke("smoke_get_config");

    await runCheck("initial_ui", async () => {
      const ver = el("app-version").textContent.trim();
      assert(/^v\d+\.\d+\.\d+$/.test(ver), `unexpected version badge: ${ver}`);
      assert(isVisible(el("dropzone")), "dropzone should be visible initially");
      assert(!isVisible(el("viewer-viewport")), "viewer-viewport should be hidden initially");
      assert(!isVisible(el("file-bar")), "file-bar should be hidden initially");
      assert(el("btn-remove-file").disabled, "btn-remove-file should be disabled initially");
      assert(el("btn-export-page").disabled, "export-page should be disabled initially");
      assert(el("btn-export-all").disabled, "export-all should be disabled initially");
      return `version=${ver}`;
    });

    await runCheck("drag_drop_load", async () => {
      await invoke("smoke_emit_drag_drop", { path: cfg.examPdf });
      await waitFor(
        "drag-drop preview loaded",
        () =>
          isVisible(el("viewer-viewport")) &&
          !isVisible(el("dropzone")) &&
          el("page-total").textContent.trim() === "/ 2" &&
          el("split-left-img").naturalWidth === 595 &&
          el("split-right-img").naturalWidth === 595 &&
          el("status-text").textContent.startsWith("準備完了"),
        10000
      );
      assert(
        el("file-label").textContent.trim() === "synthetic_exam_2p.pdf",
        `unexpected file-label: ${el("file-label").textContent}`
      );
      const metricsText = el("metrics").textContent;
      assert(metricsText.includes("物理寸法"), `metrics missing 物理寸法: ${metricsText}`);
      assert(metricsText.includes("文字領域比率"), `metrics missing 文字領域比率: ${metricsText}`);
      assert(el("fallback-notice").hidden, "fallback-notice should be hidden on synthetic exam page");
      assert(
        el("split-left-tag").textContent.includes("原本"),
        `unexpected left badge: ${el("split-left-tag").textContent}`
      );
      assert(
        el("split-right-tag").textContent.includes("古典"),
        `unexpected right badge: ${el("split-right-tag").textContent}`
      );
      return `file=synthetic_exam_2p.pdf, left=595x842, right=595x842`;
    });

    await runCheck("split_slider_and_modes", async () => {
      const divider = el("split-divider");
      const frame = el("split-frame");
      const beforeLeft = divider.style.left;
      const beforeClip = el("split-after-clip").style.clipPath;
      const rect = frame.getBoundingClientRect();
      const targetX = rect.left + rect.width * 0.28;
      const targetY = rect.top + rect.height * 0.5;
      divider.dispatchEvent(
        new PointerEvent("pointerdown", {
          bubbles: true,
          cancelable: true,
          pointerId: 1,
          clientX: rect.left + rect.width * 0.5,
          clientY: targetY,
        })
      );
      window.dispatchEvent(
        new PointerEvent("pointermove", {
          bubbles: true,
          cancelable: true,
          pointerId: 1,
          clientX: targetX,
          clientY: targetY,
        })
      );
      window.dispatchEvent(
        new PointerEvent("pointerup", {
          bubbles: true,
          cancelable: true,
          pointerId: 1,
          clientX: targetX,
          clientY: targetY,
        })
      );
      await raf();
      const afterLeft = divider.style.left;
      const afterClip = el("split-after-clip").style.clipPath;
      assert(afterLeft !== beforeLeft, `split divider did not move: ${beforeLeft} -> ${afterLeft}`);
      assert(afterClip !== beforeClip, `clipPath did not update: ${beforeClip} -> ${afterClip}`);

      el("mode-side").click();
      await raf();
      assert(isVisible(el("side-wrap")), "side-wrap should be visible in side mode");
      assert(!isVisible(el("split-frame")), "split-frame should be hidden in side mode");

      el("btn-mask").click();
      await waitFor(
        "mask overlay loaded",
        () =>
          isVisible(el("side-mask-img")) &&
          el("side-mask-img").naturalWidth > 0 &&
          el("status-text").textContent.startsWith("準備完了"),
        10000
      );
      const maskDims = `${el("side-mask-img").naturalWidth}x${el("side-mask-img").naturalHeight}`;

      el("mode-split").click();
      await raf();
      assert(isVisible(el("split-frame")), "split-frame should be visible in split mode");
      assert(
        isVisible(el("split-mask-img")) && el("split-mask-img").naturalWidth > 0,
        "split-mask-img should be visible and loaded"
      );

      el("btn-diff").click();
      await waitFor(
        "diff overlay loaded",
        () =>
          isVisible(el("split-diff-img")) &&
          el("split-diff-img").naturalWidth > 0 &&
          el("metrics").textContent.includes("差分画素比率") &&
          el("status-text").textContent.startsWith("準備完了"),
        10000
      );
      el("btn-diff").click();
      await waitFor(
        "diff overlay hidden",
        () => !isVisible(el("split-diff-img")) && el("status-text").textContent.startsWith("準備完了"),
        5000
      );

      setSelect("right-strength", "crisp");
      await waitFor(
        "crisp preset applied",
        () =>
          el("split-right-tag").textContent.includes("くっきり") &&
          el("status-text").textContent.startsWith("準備完了"),
        10000
      );
      setSelect("right-strength", "standard");
      await waitFor(
        "standard preset restored",
        () =>
          el("split-right-tag").textContent.includes("標準") &&
          el("status-text").textContent.startsWith("準備完了"),
        10000
      );

      assert(el("right-despeckle").checked === true, "right-despeckle should default to checked");
      el("right-despeckle").checked = false;
      el("right-despeckle").dispatchEvent(new Event("change", { bubbles: true }));
      await waitFor(
        "despeckle off applied",
        () => !el("right-despeckle").checked && el("status-text").textContent.startsWith("準備完了"),
        10000
      );
      el("right-despeckle").checked = true;
      el("right-despeckle").dispatchEvent(new Event("change", { bubbles: true }));
      await waitFor(
        "despeckle on restored",
        () => el("right-despeckle").checked && el("status-text").textContent.startsWith("準備完了"),
        10000
      );

      assert(el("right-whiten-bg").checked === true, "right-whiten-bg should default to checked");
      el("right-whiten-bg").checked = false;
      el("right-whiten-bg").dispatchEvent(new Event("change", { bubbles: true }));
      await waitFor(
        "whiten-bg off applied",
        () => !el("right-whiten-bg").checked && el("status-text").textContent.startsWith("準備完了"),
        10000
      );
      el("right-whiten-bg").checked = true;
      el("right-whiten-bg").dispatchEvent(new Event("change", { bubbles: true }));
      await waitFor(
        "whiten-bg on restored",
        () => el("right-whiten-bg").checked && el("status-text").textContent.startsWith("準備完了"),
        10000
      );
      return `divider=${afterLeft}, mask=${maskDims}, diff=ok, preset=ok, despeckle=ok, whitenBg=ok`;
    });

    await runCheck("scale_2x_physical_sync_zoom_and_pan", async () => {
      setSelect("right-scale", "2x");
      await waitFor(
        "2x preview loaded",
        () =>
          el("split-left-img").naturalWidth === 595 &&
          el("split-right-img").naturalWidth === 1190 &&
          el("status-text").textContent.startsWith("準備完了"),
        15000
      );

      el("mode-side").click();
      await raf();
      const widths = {};
      for (const z of ["fit", "1", "2", "4"]) {
        const btn = document.querySelector(`.zoom-btn[data-zoom="${z}"]`);
        assert(btn, `missing zoom button: ${z}`);
        btn.click();
        await raf();
        const l = el("side-left-frame").getBoundingClientRect();
        const r = el("side-right-frame").getBoundingClientRect();
        assert(
          Math.abs(l.width - r.width) <= 1 && Math.abs(l.height - r.height) <= 1,
          `zoom=${z} physical mismatch: left=${l.width}x${l.height}, right=${r.width}x${r.height}`
        );
        widths[z] = Math.round(l.width);
      }
      assert(
        widths["1"] < widths["2"] && widths["2"] < widths["4"],
        `zoom widths not strictly increasing: ${JSON.stringify(widths)}`
      );

      el("mode-split").click();
      await raf();
      const vp = el("viewer-viewport");
      assert(
        vp.scrollWidth > vp.clientWidth && vp.scrollHeight > vp.clientHeight,
        `expected scrollable overflow at 400%: scroll=${vp.scrollWidth}x${vp.scrollHeight}, client=${vp.clientWidth}x${vp.clientHeight}`
      );
      const centerScrollAt400 = `${Math.round(vp.scrollLeft)},${Math.round(vp.scrollTop)}`;
      assert(
        vp.scrollLeft > 0 || vp.scrollTop > 0,
        `expected center-preserving zoom to scroll into page center, got (${centerScrollAt400})`
      );
      vp.scrollLeft = 0;
      vp.scrollTop = 0;
      await raf();
      const vpRect = vp.getBoundingClientRect();
      const frameRect = el("split-frame").getBoundingClientRect();
      assert(
        frameRect.top >= vpRect.top - 1 && frameRect.left >= vpRect.left - 1,
        `top-left clipped at scroll(0,0): frame=(${frameRect.left.toFixed(1)},${frameRect.top.toFixed(1)}) vp=(${vpRect.left.toFixed(1)},${vpRect.top.toFixed(1)})`
      );

      vp.dispatchEvent(
        new PointerEvent("pointerdown", {
          bubbles: true,
          cancelable: true,
          pointerId: 2,
          clientX: vpRect.left + 260,
          clientY: vpRect.top + 260,
        })
      );
      window.dispatchEvent(
        new PointerEvent("pointermove", {
          bubbles: true,
          cancelable: true,
          pointerId: 2,
          clientX: vpRect.left + 120,
          clientY: vpRect.top + 100,
        })
      );
      window.dispatchEvent(
        new PointerEvent("pointerup", {
          bubbles: true,
          cancelable: true,
          pointerId: 2,
          clientX: vpRect.left + 120,
          clientY: vpRect.top + 100,
        })
      );
      await raf();
      assert(
        vp.scrollLeft > 0 && vp.scrollTop > 0,
        `pan did not scroll viewport: scrollLeft=${vp.scrollLeft}, scrollTop=${vp.scrollTop}`
      );
      const panX = Math.round(vp.scrollLeft);
      const panY = Math.round(vp.scrollTop);
      const fitBtn = document.querySelector('.zoom-btn[data-zoom="fit"]');
      fitBtn.click();
      await raf();
      return `widths=${JSON.stringify(widths)}, center400=(${centerScrollAt400}), pan=(${panX},${panY})`;
    });

    await runCheck("page_navigation", async () => {
      el("btn-next").click();
      await waitFor(
        "page 2 loaded",
        () => el("page-input").value === "2" && el("status-text").textContent.startsWith("準備完了"),
        10000
      );
      assert(!el("btn-prev").disabled, "btn-prev should be enabled on page 2");
      assert(el("btn-next").disabled, "btn-next should be disabled on page 2");

      el("btn-prev").click();
      await waitFor(
        "page 1 loaded",
        () => el("page-input").value === "1" && el("status-text").textContent.startsWith("準備完了"),
        10000
      );
      assert(el("btn-prev").disabled, "btn-prev should be disabled on page 1");
      assert(!el("btn-next").disabled, "btn-next should be enabled on page 1");
      return "1 -> 2 -> 1";
    });

    await runCheck("file_list_add_switch_remove", async () => {
      const origOpen = window.__TAURI__.dialog.open;
      try {
        assert(isVisible(el("file-bar")), "file-bar should be visible after loading a file");
        assert(document.querySelectorAll(".file-tab").length === 1, "expected 1 initial file tab");

        window.__TAURI__.dialog.open = async () => [cfg.cancelPdf];
        el("btn-add-file").click();
        await waitFor(
          "second file added and active",
          () =>
            document.querySelectorAll(".file-tab").length === 2 &&
            el("file-label").textContent.trim() === "synthetic_cancel_8p.pdf" &&
            el("page-total").textContent.trim() === "/ 8" &&
            el("status-text").textContent.startsWith("準備完了"),
          15000
        );

        document.querySelectorAll(".file-tab")[0].click();
        await waitFor(
          "switched back to first file",
          () =>
            el("file-label").textContent.trim() === "synthetic_exam_2p.pdf" &&
            el("page-total").textContent.trim() === "/ 2" &&
            el("status-text").textContent.startsWith("準備完了"),
          10000
        );

        document.querySelectorAll(".file-tab-close")[1].click();
        await raf();
        assert(
          document.querySelectorAll(".file-tab").length === 1,
          "expected 1 tab after closing second tab"
        );
        assert(
          el("file-label").textContent.trim() === "synthetic_exam_2p.pdf",
          "expected first file to stay active"
        );

        el("btn-remove-file").click();
        await raf();
        assert(isVisible(el("dropzone")), "dropzone should reappear after removing last file");
        assert(!isVisible(el("viewer-viewport")), "viewer-viewport should hide after removing last file");
        assert(!isVisible(el("file-bar")), "file-bar should hide after removing last file");
        assert(el("file-label").textContent.trim() === "未選択", "file-label should reset to 未選択");
        assert(el("btn-export-page").disabled, "export-page should disable when empty");

        window.__TAURI__.dialog.open = async () => [cfg.examPdf];
        el("btn-open").click();
        await waitFor(
          "exam PDF reopened",
          () =>
            el("file-label").textContent.trim() === "synthetic_exam_2p.pdf" &&
            document.querySelectorAll(".file-tab").length === 1 &&
            el("status-text").textContent.startsWith("準備完了"),
          10000
        );
        return "add -> switch -> close tab -> remove last -> reopen";
      } finally {
        window.__TAURI__.dialog.open = origOpen;
      }
    });

    await runCheck("export_single_page_png_and_reveal", async () => {
      const origSave = window.__TAURI__.dialog.save;
      window.__TAURI__.dialog.save = async () => cfg.outPagePng;
      try {
        el("btn-export-page").click();
        await waitFor(
          "single page export finished",
          () => el("status-text").textContent.startsWith("書き出し完了"),
          20000
        );
        const status = el("status-text").textContent.trim();
        assert(
          /^書き出し完了 \(1 頁, \d+ ms\)$/.test(status),
          `unexpected export status text: ${status}`
        );
        assert(isVisible(el("btn-reveal")), "btn-reveal should be visible after export");
        el("btn-reveal").click();
        await sleep(150);
        return status;
      } finally {
        window.__TAURI__.dialog.save = origSave;
      }
    });

    await runCheck("export_full_2x_pdf_with_progress", async () => {
      const origSave = window.__TAURI__.dialog.save;
      let progressCount = 0;
      const unlisten = await listen("doc-restoration://progress", () => {
        progressCount += 1;
      });
      const prevStatus = el("status-text").textContent.trim();
      window.__TAURI__.dialog.save = async () => cfg.outFullPdf;
      try {
        el("btn-export-all").click();
        await waitFor(
          "full PDF export started",
          () => el("btn-export-all").disabled || el("status-text").textContent.trim() !== prevStatus,
          5000,
          10
        );
        await waitFor(
          "full PDF export finished",
          () =>
            !el("btn-export-all").disabled &&
            el("status-text").textContent.startsWith("書き出し完了"),
          30000
        );
        const status = el("status-text").textContent.trim();
        assert(
          /^書き出し完了 \(2 頁, \d+ ms\)$/.test(status),
          `unexpected full PDF export status text: ${status}`
        );
        assert(progressCount >= 2, `expected >=2 progress events, got ${progressCount}`);
        assert(isVisible(el("btn-reveal")), "btn-reveal should be visible after PDF export");
        el("btn-reveal").click();
        await sleep(150);
        return `${status}, progressEvents=${progressCount}`;
      } finally {
        unlisten();
        window.__TAURI__.dialog.save = origSave;
      }
    });

    await runCheck("cancel_export_recovery", async () => {
      const origOpen = window.__TAURI__.dialog.open;
      const origSave = window.__TAURI__.dialog.save;
      let cancelClicked = false;
      const unlisten = await listen("doc-restoration://progress", () => {
        if (!cancelClicked && !el("btn-cancel").hidden) {
          cancelClicked = true;
          el("btn-cancel").click();
        }
      });
      try {
        window.__TAURI__.dialog.open = async () => cfg.cancelPdf;
        el("btn-open").click();
        await waitFor(
          "cancel fixture loaded",
          () =>
            el("file-label").textContent.trim() === "synthetic_cancel_8p.pdf" &&
            el("status-text").textContent.startsWith("準備完了"),
          15000
        );
        assert(el("right-scale").value === "2x", "expected right-scale to remain 2x");
        window.__TAURI__.dialog.save = async () => cfg.outCancelPdf;
        el("btn-export-all").click();
        await waitFor(
          "cancelled export returned to idle",
          () => cancelClicked && !el("btn-export-all").disabled && el("btn-cancel").hidden,
          30000
        );
        const errText = el("error-banner").textContent.trim();
        assert(isVisible(el("error-banner")), "error-banner should show cancellation message");
        assert(errText.includes("キャンセル"), `expected キャンセル in error banner: ${errText}`);
        return errText;
      } finally {
        unlisten();
        window.__TAURI__.dialog.open = origOpen;
        window.__TAURI__.dialog.save = origSave;
      }
    });

    await runCheck("error_recovery", async () => {
      const origOpen = window.__TAURI__.dialog.open;
      try {
        window.__TAURI__.dialog.open = async () => cfg.corruptPdf;
        el("btn-open").click();
        await waitFor(
          "corrupt PDF error shown",
          () =>
            isVisible(el("error-banner")) &&
            el("error-banner").textContent.includes("読み込めません"),
          10000
        );
        const corruptErr = el("error-banner").textContent.trim();

        window.__TAURI__.dialog.open = async () => cfg.examPdf;
        el("btn-open").click();
        await waitFor(
          "recovered with exam PDF",
          () =>
            el("file-label").textContent.trim() === "synthetic_exam_2p.pdf" &&
            !isVisible(el("error-banner")) &&
            el("status-text").textContent.startsWith("準備完了"),
          10000
        );

        setSelect("right-method", "onnx");
        await waitFor(
          "empty ONNX prompt shown",
          () => isVisible(el("error-banner")) && el("error-banner").textContent.includes("参照してください"),
          5000
        );
        const modelInput = el("right-model-path");
        modelInput.value = cfg.missingModelOnnx;
        modelInput.dispatchEvent(new Event("change", { bubbles: true }));
        await waitFor(
          "missing ONNX error shown",
          () =>
            isVisible(el("error-banner")) &&
            el("error-banner").textContent.includes("復元処理に失敗しました"),
          10000
        );
        const modelErr = el("error-banner").textContent.trim();
        return `corrupt=${corruptErr} | onnx=${modelErr}`;
      } finally {
        window.__TAURI__.dialog.open = origOpen;
      }
    });

    await runCheck("disk_artifact_verification", async () => {
      const verified = await invoke("smoke_verify_outputs");
      return JSON.stringify(verified);
    });
  } catch (err) {
    checks.push({
      name: "driver_bootstrap",
      passed: false,
      detail: String(err?.message ?? err),
      elapsedMs: Math.round(performance.now() - t0),
    });
  }

  const passed = checks.length > 0 && checks.every((c) => c.passed);
  const report = {
    passed,
    checks,
    totalElapsedMs: Math.round(performance.now() - t0),
  };
  await invoke("smoke_finish", { report });
})();
