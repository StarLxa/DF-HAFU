import { api, icon, esc } from "./ui.js";

// Each navigation gets one opportunity. Resizing, paging and polling only read cached data.
export function createSync({ name, refresh, challenge }) {
  let entry = true,
    running = false,
    feedback,
    reset;
  function paint() {
    for (const b of document.querySelectorAll("[data-act=sync]")) {
      if (!b.dataset.label) b.dataset.label = b.textContent;
      b.setAttribute("aria-live", "polite");
      b.disabled = running;
      b.setAttribute("aria-busy", String(running));
      b.dataset.phase = feedback?.phase || "idle";
      b.innerHTML =
        icon(feedback?.glyph || "sync") +
        esc(feedback?.label || b.dataset.label);
      b.title = feedback?.detail || "同步战绩";
      b.setAttribute("aria-label", feedback?.detail || b.textContent);
    }
  }
  async function run(visit = false, proof = null) {
    if (running) return;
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
      if (result.required)
        feedback = { phase: "verify", glyph: "shield", label: "待验证" };
      else if (result.skipped) feedback = null;
      else if (result.ok)
        feedback = {
          phase: "done",
          glyph: "done",
          label: result.added > 0 ? "新增 " + result.added + " 局" : "已同步",
        };
      else
        feedback = {
          phase: "failed",
          glyph: "alert",
          label: "同步失败",
          detail: result.message,
        };
      await refresh();
    } catch (e) {
      const wait = e.message.match(/(\d+) 秒/);
      feedback = {
        phase: "failed",
        glyph: "alert",
        label:
          e.status === 409
            ? "更新中"
            : wait
              ? wait[1] + " 秒后重试"
              : result?.ok
                ? "读取失败"
                : "同步失败",
        detail: e.message,
      };
    } finally {
      running = false;
      paint();
      reset = setTimeout(
        () => {
          feedback = null;
          paint();
        },
        feedback?.phase === "failed" ? 5500 : 2600,
      );
    }
    if (result?.required) await challenge();
  }
  function render(view) {
    paint();
    if (!entry) return;
    entry = false;
    if (view.autoSync && view.sync && !view.required) void run(true);
  }
  return {
    render,
    run,
    get entry() {
      return entry;
    },
    get busy() {
      return running;
    },
  };
}
