import { api, icon, esc } from "./ui.js";

// The server supplies a duration. Recompute from a deadline after sleep or a hidden tab.
export function createSync({ name, refresh, challenge }) {
  let entry = true,
    running = false,
    feedback,
    reset,
    timer,
    deadline = 0,
    channel,
    syncSummary;

  function updateWait(data) {
    if (data.required || data.sync === false) deadline = 0;
    else if (Number.isFinite(data.syncWaitMs)) {
      const next = Date.now() + data.syncWaitMs;
      if (next > deadline + 1000) syncSummary = null;
      deadline = next;
    }
  }

  function paint() {
    clearTimeout(timer);
    const left = Math.max(0, deadline - Date.now());
    const seconds = Math.ceil(left / 1000);
    const cooling = left > 0 && !running && !feedback;
    for (const b of document.querySelectorAll("[data-act=sync]")) {
      if (!b.dataset.label) b.dataset.label = b.textContent;
      b.disabled = running || left > 0;
      b.dataset.phase = cooling ? "cooldown" : feedback?.phase || "idle";
      b.setAttribute("aria-live", cooling ? "off" : "polite");
      b.setAttribute("aria-busy", String(running));
      const label = cooling
        ? seconds + "s"
        : feedback?.label || b.dataset.label;
      b.innerHTML = icon(feedback?.glyph || "sync") + esc(label);
      b.title = cooling
        ? (syncSummary || "") + seconds + " 秒后可再次同步"
        : feedback?.detail || "同步战绩";
      b.setAttribute(
        "aria-label",
        cooling ? b.title : feedback?.detail || label,
      );
    }
    if (left > 0) timer = setTimeout(paint, left - (seconds - 1) * 1000);
  }

  // A different tab may use an alias. Only broadcast an invalidation, never account data.
  function watchTabs() {
    if (channel || typeof BroadcastChannel === "undefined") return;
    try {
      channel = new BroadcastChannel("hafu.sync");
      channel.onmessage = () => {
        if (!running && !entry) refresh().catch(() => {});
      };
    } catch {
      // Storage-restricted frames still receive the deadline on each view.
    }
  }

  function notifyTabs() {
    channel?.postMessage("updated");
  }

  async function run(visit = false, proof = null) {
    if (running || (!proof && deadline > Date.now())) return;
    entry = false;
    clearTimeout(reset);
    running = true;
    feedback = { phase: "loading", label: "同步中" };
    paint();
    let result;
    try {
      const data = { name: name() };
      result = await (proof
        ? api("verify", { ...data, ...proof })
        : api("sync", { ...data, visit }));
      updateWait(result);
      if (result.required)
        feedback = { phase: "verify", glyph: "shield", label: "待验证" };
      else if (result.skipped) feedback = null;
      else if (result.ok) {
        syncSummary =
          result.added > 0 ? "新增 " + result.added + " 局 · " : "已同步 · ";
        feedback =
          deadline > Date.now()
            ? null
            : { phase: "done", glyph: "done", label: "已同步" };
        notifyTabs();
      } else {
        feedback = {
          phase: "failed",
          glyph: "alert",
          label: result.expired ? "授权已过期" : "同步失败",
          detail: result.message,
        };
      }
      await refresh();
    } catch (e) {
      const wait = e.status === 429 && e.message.match(/(\d+) 秒/);
      if (wait) {
        // Support an older backend while a deployment is in progress.
        deadline = Date.now() + Number(wait[1]) * 1000;
        feedback = null;
      } else if (e.status === 409) {
        feedback = { phase: "pending", label: "更新中" };
        setTimeout(() => refresh().catch(() => {}), 1500);
      } else {
        feedback = {
          phase: "failed",
          glyph: "alert",
          label: result?.ok
            ? "读取失败"
            : e.status === 429
              ? "请求受限"
              : "同步失败",
          detail: e.message,
        };
      }
    } finally {
      running = false;
      paint();
      if (feedback)
        reset = setTimeout(
          () => {
            feedback = null;
            paint();
          },
          feedback.phase === "failed" ? 5500 : 2600,
        );
    }
    if (result?.required) await challenge();
  }
  function render(view) {
    if (view.sync) watchTabs();
    updateWait(view);
    paint();
    if (!entry) return;
    entry = false;
    if (view.autoSync && view.sync && !view.required) void run(true);
  }
  return {
    render,
    run,
    notifyTabs,
    get entry() {
      return entry;
    },
    get busy() {
      return running;
    },
  };
}
