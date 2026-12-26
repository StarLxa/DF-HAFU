const $ = (s) => document.querySelector(s),
  root = $("#app"),
  modal = $("#modal"),
  path = location.pathname.replace(/\/$/, "") || "/",
  esc = (x) =>
    String(x ?? "").replace(
      /[&<>"']/g,
      (t) =>
        ({
          "&": "&amp;",
          "<": "&lt;",
          ">": "&gt;",
          '"': "&quot;",
          "'": "&#39;",
        })[t],
    );

// Delegate once so rerendered controls and dialogs share the same tap handling.
export function bindControlTaps() {
  const selector = 'button, [role="button"], a[href], summary';
  const disabled = (el) =>
    el.disabled ||
    el.matches(':disabled, [aria-disabled="true"], [aria-busy="true"]');
  let tap;
  const cancel = () => {
    tap = null;
  };
  const moved = (point) =>
    point.identifier !== tap.id ||
    Math.hypot(point.clientX - tap.x, point.clientY - tap.y) > 10;

  document.addEventListener(
    "touchstart",
    (e) => {
      cancel();
      if (e.touches.length !== 1 || e.defaultPrevented) return;
      const control = e.target.closest(selector);
      if (!control || !(root.contains(control) || modal.contains(control)))
        return;
      const t = e.touches[0];
      tap = {
        control,
        enabled: !disabled(control),
        id: t.identifier,
        x: t.clientX,
        y: t.clientY,
        at: e.timeStamp,
      };
    },
    { passive: true },
  );
  document.addEventListener(
    "touchmove",
    (e) => {
      if (tap && (e.touches.length !== 1 || moved(e.touches[0]))) cancel();
    },
    { passive: true },
  );
  document.addEventListener("touchcancel", cancel);
  document.addEventListener(
    "touchend",
    (e) => {
      if (!tap) return;
      const { control, enabled, at } = tap;
      const single =
        !e.touches.length &&
        e.changedTouches.length === 1 &&
        !moved(e.changedTouches[0]) &&
        e.target.closest(selector) === control;
      cancel();
      if (!single || !e.cancelable || e.defaultPrevented) return;
      // Long presses on links belong to the browser's context menu.
      if (control.matches("a[href]") && e.timeStamp - at >= 500) return;
      // Cancel the native double-tap and synthesized click together. Use the
      // existing click path for keyboard parity, form validation and busy guards.
      e.preventDefault();
      if (enabled && control.isConnected && !disabled(control)) control.click();
    },
    { passive: false },
  );
}

const icons = {
  expand: "M4 9V4h5m6 0h5v5M4 15v5h5m6 0h5v-5",
  shrink: "M4 9h5V4m6 0v5h5M4 15h5v5m6 0v-5h5",
  line: "M3 18l6-7 4 3 8-9m-6 0h6v6",
  done: "M4 12l5 5L20 6",
  notice: "M3 10h5l12-6v16L8 14H3zM8 10v4m-3 0 2 6h3l-2-6",
  calendar: "M4 5h16v16H4zM4 10h16M8 3v4m8-4v4M8 14h2m4 0h2m-8 3h2",
  clock: "M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20m0 5v5l4 2",
  qr: "M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h3v3h-3zM20 14v3m-6 4h3m3 0h1v-1M6.5 6.5h.01m11 0h.01m-11 11h.01",
  grid: "M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z",
  external: "M14 4h6v6m0-6L10 14m0-9H4v15h15v-6",
  shield: "M12 2 3 6v5q0 7 9 11 9-4 9-11V6zM8 12l3 3 5-6",
  alert: "M12 3 2 21h20zM12 10v4m0 3h.01",
  tag: "M3 3h9l10 10-9 9L3 12zM7 7h.02",
  flip: "M4 8h16l-4-4m4 12H4l4 4",
  question:
    "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M9 9a3 3 0 1 1 4.5 2.6Q12 12.5 12 14m0 3h.01",
  arrow: "M4 12h16m-6-6 6 6-6 6",
  sync: "M20 10A8 8 0 0 0 6 6L3 9m0-6v6h6m-5 5a8 8 0 0 0 14 4l3-3m0 6v-6h-6",
  goal: "M20 12a8 8 0 1 1-8-8m4 8a4 4 0 1 1-4-4m0 4L22 2m-1 5h-4V3",
  home: "M3 11 12 3l9 8v10h-6v-7H9v7H3z",
  lock: "M5 10h14v11H5zM8 10V6a4 4 0 0 1 8 0v4m-4 4v3",
  game: "M7 6h10q3 0 4 6l1 5q-1 5-6-1H8q-5 6-6 1l1-5q1-6 4-6M6 11h4m-2-2v4m7-2h.1m2-2h.1",
  rows: "M7 5h14M7 12h14M7 19h14M3 5h.1M3 12h.1M3 19h.1",
  user: "M5 21v-2a5 5 0 0 1 5-5h4a5 5 0 0 1 5 5v2M16 7a4 4 0 1 1-8 0 4 4 0 0 1 8 0",
  chart: "M3 3v18h18M7 15l4-5 4 2 6-8",
  coins: "M4 6h15v14H4a2 2 0 0 1-2-2V6q0-3 4-3h11v3m4 5h-6v5h6z",
  exit: "M10 3H4v18h6m0-9h12m-5-5 5 5-5 5",
  gear: "M10 2h4l1 3 2 1 3-1 2 4-3 2v2l3 2-2 4-3-1-2 1-1 3h-4l-1-3-2-1-3 1-2-4 3-2v-2L2 9l2-4 3 1 2-1zM15 12a3 3 0 1 1-6 0 3 3 0 1 1 6 0",
  copy: "M8 8h13v13H8zM4 16H3V3h13v1",
  close: "M5 5l14 14M5 19 19 5",
  globe: "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M3 12h18M12 3q-8 9 0 18 8-9 0-18",
  plus: "M12 4v16M4 12h16",
  prev: "M15 6l-6 6 6 6",
  next: "M9 6l6 6-6 6",
};
const icon = (k) =>
  `<svg class="icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${icons[k]}"/></svg>`;
const mark = `<svg viewBox="0 0 40 40" class="logo" fill="currentColor"><path d="M9 4h9l-3 12h11l3-12h9l-8 32h-9l3-12H13l-3 12H1z"/><path opacity=".42" d="M3 4h4L4 16H0zM33 24h5l-3 12h-5z"/></svg>`;
const brand = `<a class="brand" href="/">${mark}HAFU<i>哈夫克账本</i></a>`;
const ico = (name, act, label) =>
  `<button type="button" class="ico ghost" title="${label}" aria-label="${label}" data-act="${act}">${icon(name)}</button>`;
const btn = (label, act, cls = "") =>
  `<button type="button" class="${cls}" data-act="${esc(act)}">${label}</button>`;
const link = (href, label, cls = "") =>
  `<a class="btn ${cls}" href="${esc(href)}">${label}</a>`;
const input = (key, label, value = "", type = "text", attrs = "required") =>
  `<label>${label}<input name="${key}" type="${type}" value="${esc(value)}" ${attrs}></label>`;
const select = (key, label, opts, value) =>
  `<label>${label}<select name="${key}">${Object.entries(opts)
    .map(
      ([k, v]) =>
        `<option value="${esc(k)}" ${String(value) == k ? "selected" : ""}>${esc(v)}</option>`,
    )
    .join("")}</select></label>`;
const check = (k, l, b, dis = false) =>
  `<label class="check"><input type="checkbox" name="${esc(k)}" ${b ? "checked" : ""} ${dis ? "disabled" : ""}>${esc(l)}</label>`;
const form = (id, fields, title = "保存更改") =>
  `<form id="${id}">${fields}<div role="alert" class="empty error"></div><button class="primary">${title}</button></form>`;
const card = (title, html, cls = "") =>
  `<section class="card stack ${cls}">${title ? `<h2>${title}</h2>` : ""}${html}</section>`;
const head = (title, more = "") =>
  `<div class="spread"><h1>${esc(title)}</h1>${more}</div>`;
const pair = (k, v) =>
  `<div class="spread entry"><span>${k}</span><strong>${v}</strong></div>`;
const dl = (entries) =>
  `<dl>${entries.map(([k, v]) => `<dt>${esc(k)}</dt><dd>${esc(v ?? "—")}</dd>`).join("")}</dl>`;
const blank = (label) => `<div class="emptybox">${esc(label)}</div>`;
const now = () => Math.floor(Date.now() / 1000),
  bj = (t) => new Date(t * 1000 + 28800000).toISOString(),
  time = (t) => (t ? bj(t).slice(0, 19).replace("T", " ") : "—"),
  dt = (t) => (t ? bj(t).slice(0, 16) : ""),
  today = () => Math.floor((now() + 28800) / 86400) * 86400 - 28800;
const amount = (x, sign = false, full = false) => {
  if (x == null) return "—";
  let v = Math.abs(x),
    p = x < 0 ? "−" : sign && x > 0 ? "+" : "";
  if (!full)
    for (const [n, k] of [
      [1e9, "B"],
      [1e6, "M"],
      [1e3, "K"],
    ])
      if (v >= n) return p + (v / n).toFixed(2) + k;
  return p + v.toLocaleString("zh-CN");
};
const money = (x, full = false) =>
  `<span class="${x < 0 ? "down" : "up"}" title="${amount(x, true, true)}">${amount(x, true, full)}</span>`;
async function api(op, data = {}) {
  const r = await fetch("/api/" + op, {
    method: "POST",
    headers: { "Content-Type": "application/json", "X-Hafu": "2" },
    body: JSON.stringify(data),
    cache: "no-store",
  });
  const v = await r.json().catch(() => ({ error: "服务响应异常" }));
  if (!r.ok)
    throw Object.assign(Error(v.error || "请求失败"), { status: r.status });
  return v;
}
function flag(text, tone = "ok") {
  return `<span class="status ${tone}"><i></i>${esc(text)}</span>`;
}
function renewalTime(row) {
  if (row?.halted) return "需重新扫码";
  if (row?.due == null) return "暂停";
  return row.due <= now() ? "等待执行" : time(row.due);
}
// Wireframe elevation lines drawn in local SVG coordinates.
function terrainArt() {
  let lines = "";
  for (let j = 0; j < 34; j++) {
    const d = Array.from({ length: 97 }, (_, i) => {
      const x = i * 6,
        y =
          111 +
          j * 3.3 +
          10 * Math.sin(i * 0.18 + j * 0.12) -
          79 * Math.exp(-(((i - 63 + j * 0.45) / 11) ** 2)) -
          40 * Math.exp(-(((i - 87 - j * 0.5) / 10) ** 2)) -
          31 * Math.exp(-(((i - 27 - j * 0.7) / 8) ** 2)) +
          4 * Math.cos(i * 0.38 + j * 0.07);
      return (i ? "L" : "M") + x + " " + Math.round(y);
    }).join("");
    lines += `<path opacity="${(0.72 - j * 0.016).toFixed(2)}" d="${d}"/>`;
  }
  return `<svg class="relief" aria-hidden="true" viewBox="0 0 576 200" fill="none" stroke="currentColor" stroke-width=".85">${lines}<path d="M378 32v72M351 32h54" stroke-dasharray="2 3"/><circle cx="378" cy="32" r="11"/><circle cx="378" cy="32" r="4" fill="currentColor"/></svg>`;
}
export {
  $,
  root,
  modal,
  path,
  esc,
  icon,
  mark,
  brand,
  ico,
  btn,
  link,
  input,
  select,
  check,
  form,
  card,
  head,
  pair,
  dl,
  blank,
  now,
  bj,
  time,
  dt,
  today,
  amount,
  money,
  api,
  flag,
  renewalTime,
  terrainArt,
};
