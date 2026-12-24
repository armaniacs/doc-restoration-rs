(() => {
  "use strict";

  const MANIFEST_URL = "assets/demo/scenes.json";
  const el = (id) => document.getElementById(id);

  const state = {
    manifest: null,
    scene: null,
    variantA: "original",
    variantB: "onnx-2x-tf",
    split: 50,
    zoom: 1,
    panX: 0,
    panY: 0,
    dragMode: null,
    startX: 0,
    startY: 0,
    startPanX: 0,
    startPanY: 0,
  };

  function variantLabel(id) {
    const found = (state.manifest?.variants || []).find((v) => v.id === id);
    return found ? found.label : id;
  }

  function clamp(val, lo, hi) {
    return Math.min(hi, Math.max(lo, val));
  }

  function updateSplit(pct) {
    state.split = clamp(pct, 0, 100);
    const stage = el("demo-stage");
    const divider = el("demo-divider");
    stage.style.setProperty("--split", `${state.split}%`);
    divider.setAttribute("aria-valuenow", String(Math.round(state.split)));
  }

  function maxPanOffsets() {
    const stage = el("demo-stage");
    const w = stage.clientWidth || 1;
    const h = stage.clientHeight || 1;
    return {
      maxX: ((state.zoom - 1) * w) / 2,
      maxY: ((state.zoom - 1) * h) / 2,
    };
  }

  function applyTransform() {
    const stage = el("demo-stage");
    const layerA = el("demo-img-a");
    const layerB = el("demo-img-b");
    if (state.zoom <= 1) {
      state.panX = 0;
      state.panY = 0;
    } else {
      const { maxX, maxY } = maxPanOffsets();
      state.panX = clamp(state.panX, -maxX, maxX);
      state.panY = clamp(state.panY, -maxY, maxY);
    }
    const tx = `${state.panX.toFixed(1)}px`;
    const ty = `${state.panY.toFixed(1)}px`;
    const transform = `translate(${tx}, ${ty}) scale(${state.zoom})`;
    layerA.style.transform = transform;
    layerB.style.transform = transform;
    stage.classList.toggle("is-zoomed", state.zoom > 1);
    stage.classList.toggle("is-pixelated", state.zoom >= 2);
    for (const btn of document.querySelectorAll("[data-zoom]")) {
      btn.classList.toggle("is-active", Number(btn.dataset.zoom) === state.zoom);
    }
  }

  function focusAt(xPct, yPct, zoom) {
    const stage = el("demo-stage");
    const w = stage.clientWidth || 640;
    const h = stage.clientHeight || 960;
    state.zoom = zoom;
    if (zoom <= 1) {
      state.panX = 0;
      state.panY = 0;
    } else {
      // Shift image so normalized point (xPct, yPct) lands at the viewport center.
      state.panX = (0.5 - xPct / 100) * w * zoom;
      state.panY = (0.5 - yPct / 100) * h * zoom;
    }
    applyTransform();
  }

  function applyImages() {
    if (!state.scene) return;
    const base = "assets/demo/";
    el("demo-img-a").src = base + state.scene.files[state.variantA];
    el("demo-img-b").src = base + state.scene.files[state.variantB];
    el("demo-badge-a").textContent = `A: ${variantLabel(state.variantA)}`;
    el("demo-badge-b").textContent = `B: ${variantLabel(state.variantB)}`;
    el("demo-select-a").value = state.variantA;
    el("demo-select-b").value = state.variantB;
  }

  function renderPresets() {
    const wrap = el("demo-presets");
    wrap.innerHTML = "";
    const label = document.createElement("span");
    label.className = "demo-presets-label";
    label.textContent = "注目箇所:";
    wrap.appendChild(label);
    for (const p of state.scene.presets || []) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "demo-btn";
      btn.textContent = p.label;
      btn.addEventListener("click", () => {
        if (p.a) state.variantA = p.a;
        if (p.b) state.variantB = p.b;
        applyImages();
        focusAt(p.x, p.y, p.zoom);
      });
      wrap.appendChild(btn);
    }
  }

  function selectScene(sceneId) {
    const scene = state.manifest.scenes.find((s) => s.id === sceneId);
    if (!scene) return;
    state.scene = scene;
    state.variantA = scene.defaultA;
    state.variantB = scene.defaultB;
    const stage = el("demo-stage");
    stage.style.aspectRatio = `${scene.width} / ${scene.height}`;
    el("demo-summary").textContent = scene.summary;
    for (const btn of document.querySelectorAll(".demo-tab")) {
      const active = btn.dataset.scene === scene.id;
      btn.classList.toggle("is-active", active);
      btn.setAttribute("aria-selected", String(active));
    }
    applyImages();
    updateSplit(scene.defaultSplit ?? 50);
    renderPresets();
    focusAt(50, 50, 1);
  }

  function populateSelects() {
    const selA = el("demo-select-a");
    const selB = el("demo-select-b");
    selA.innerHTML = "";
    selB.innerHTML = "";
    for (const v of state.manifest.variants) {
      const optA = document.createElement("option");
      optA.value = v.id;
      optA.textContent = v.label;
      selA.appendChild(optA);
      const optB = document.createElement("option");
      optB.value = v.id;
      optB.textContent = v.label;
      selB.appendChild(optB);
    }
  }

  function renderTabs() {
    const tabs = el("demo-tabs");
    tabs.innerHTML = "";
    for (const s of state.manifest.scenes) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.role = "tab";
      btn.className = "demo-tab";
      btn.dataset.scene = s.id;
      btn.textContent = s.title;
      btn.addEventListener("click", () => selectScene(s.id));
      tabs.appendChild(btn);
    }
  }

  function bindControls() {
    const stage = el("demo-stage");
    const divider = el("demo-divider");

    el("demo-select-a").addEventListener("change", (ev) => {
      state.variantA = ev.target.value;
      applyImages();
    });
    el("demo-select-b").addEventListener("change", (ev) => {
      state.variantB = ev.target.value;
      applyImages();
    });
    el("demo-swap").addEventListener("click", () => {
      const tmp = state.variantA;
      state.variantA = state.variantB;
      state.variantB = tmp;
      applyImages();
    });

    for (const btn of document.querySelectorAll("[data-zoom]")) {
      btn.addEventListener("click", () => {
        const z = Number(btn.dataset.zoom);
        if (z <= 1) {
          focusAt(50, 50, 1);
        } else {
          state.zoom = z;
          applyTransform();
        }
      });
    }

    const setSplitFromClientX = (clientX) => {
      const rect = stage.getBoundingClientRect();
      if (rect.width <= 0) return;
      updateSplit(((clientX - rect.left) / rect.width) * 100);
    };

    divider.addEventListener("pointerdown", (ev) => {
      ev.stopPropagation();
      state.dragMode = "split";
      divider.setPointerCapture(ev.pointerId);
      setSplitFromClientX(ev.clientX);
    });
    divider.addEventListener("pointermove", (ev) => {
      if (state.dragMode !== "split") return;
      setSplitFromClientX(ev.clientX);
    });
    divider.addEventListener("pointerup", () => {
      state.dragMode = null;
    });

    stage.addEventListener("pointerdown", (ev) => {
      if (state.zoom > 1) {
        state.dragMode = "pan";
        state.startX = ev.clientX;
        state.startY = ev.clientY;
        state.startPanX = state.panX;
        state.startPanY = state.panY;
        stage.classList.add("is-panning");
        stage.setPointerCapture(ev.pointerId);
      } else {
        state.dragMode = "split";
        stage.setPointerCapture(ev.pointerId);
        setSplitFromClientX(ev.clientX);
      }
    });
    stage.addEventListener("pointermove", (ev) => {
      if (state.dragMode === "split") {
        setSplitFromClientX(ev.clientX);
      } else if (state.dragMode === "pan") {
        state.panX = state.startPanX + (ev.clientX - state.startX);
        state.panY = state.startPanY + (ev.clientY - state.startY);
        applyTransform();
      }
    });
    const endDrag = () => {
      state.dragMode = null;
      stage.classList.remove("is-panning");
    };
    stage.addEventListener("pointerup", endDrag);
    stage.addEventListener("pointercancel", endDrag);

    divider.addEventListener("keydown", (ev) => {
      const step = ev.shiftKey ? 10 : 2;
      if (ev.key === "ArrowLeft") {
        ev.preventDefault();
        updateSplit(state.split - step);
      } else if (ev.key === "ArrowRight") {
        ev.preventDefault();
        updateSplit(state.split + step);
      } else if (ev.key === "Home") {
        ev.preventDefault();
        updateSplit(0);
      } else if (ev.key === "End") {
        ev.preventDefault();
        updateSplit(100);
      }
    });

    window.addEventListener("resize", () => applyTransform());
  }

  async function init() {
    try {
      const resp = await fetch(MANIFEST_URL);
      if (!resp.ok) {
        throw new Error(`HTTP ${resp.status}`);
      }
      state.manifest = await resp.json();
      populateSelects();
      renderTabs();
      bindControls();
      selectScene(state.manifest.scenes[0].id);
    } catch (err) {
      el("demo-shell").hidden = true;
      const box = el("demo-error");
      box.hidden = false;
      box.textContent = `比較デモの読み込みに失敗しました (${err.message})。ローカル確認時は python3 -m http.server -d site を経由して開いてください。`;
    }
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})();
