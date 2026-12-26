import thumbs from "/maps.js";
import {
  $,
  esc,
  icon,
  flag,
  blank,
  now,
  time,
  amount,
  money,
  pair,
  dl,
} from "./ui.js";
const types = {
    net: "净收益目标",
    total: "总资产目标",
    balance: "哈夫币余额目标",
  },
  thirds = {
    week: "近 7 日净收益",
    month: "本月净收益",
    net: "累计净收益",
    escape: "撤离率",
    count: "累计对局数",
    balance: "哈夫币余额",
  };
function progress(g) {
  const d = g.done,
    rest = g.target - d,
    pct = d == null ? 0 : Math.max(0, (d / g.target) * 100),
    days = g.end
      ? Math.max(0, Math.ceil((g.end - (g.closed || now())) / 86400))
      : 0;
  const title =
    d == null
      ? g.state === "已到期"
        ? "暂无采样"
        : "等待资产更新"
      : rest < 0
        ? "超额完成"
        : rest === 0
          ? "目标已达成"
          : "距离目标";
  return {
    title,
    pct: pct.toFixed(2) + "%",
    value: d == null ? "—" : rest < 0 ? "+" + amount(-rest) : amount(rest),
    bar: `<div class="progress"><i style="width:${Math.min(100, pct)}%"></i></div>`,
    hint:
      d < 0
        ? "累计亏损 " + amount(-d)
        : days > 0 && rest > 0 && d != null
          ? `剩 ${days} 天 · 日均需 ${amount(Math.ceil(rest / days))}`
          : `${amount(d)} / ${amount(g.target)}`,
  };
}
function metricArt(kind) {
  const coin = (x, y, n) =>
    `<g transform="translate(${x} ${y})">${Array.from({ length: n }, (_, i) => `<path transform="translate(0 ${-i * 6})" fill="var(--ink)" d="M-27 0v5a27 9 0 0 0 54 0V0"/>`).join("")}<g transform="translate(0 ${-(n - 1) * 6})"><ellipse rx="27" ry="9" fill="var(--ink)"/><ellipse rx="22" ry="6" stroke-width=".6"/><path stroke-width="2.8" d="M-3 -4l-6 8m17-8L2 4M-5 0H5"/></g></g>`;
  const art =
    kind === "coins"
      ? coin(82, 68, 7) + coin(43, 79, 4) + coin(97, 84, 2)
      : kind === "chart"
        ? [20, 38, 29, 57, 46, 76]
            .map(
              (h, i) =>
                `<path transform="translate(${i * 18 + 10} 92)" d="M0 0v-${h}l10-5 8 4v${h}l-10 5zM8 4v-${h}l10-5m-10 5-8-4" fill="currentColor" fill-opacity=".09"/>`,
            )
            .join("")
        : '<g transform="translate(73 60)"><circle r="42" stroke-dasharray="1 3"/><circle r="35"/><circle r="23"/><circle r="11"/><path d="M-49 0h34m30 0h34M0-49v34m0 30v34M0 0l39-39" /><path d="M26-26v-10l15-15v10h10L36-26z" fill="currentColor"/></g>';
  return `<svg class="metricArt" aria-hidden="true" viewBox="0 0 132 110" stroke="currentColor" stroke-width="1.25" fill="none">${art}</svg>`;
}
// Keep a manual choice across in-page updates only.
let selectedIncomeDay;
function incomeDay(v) {
  if (!("yesterday" in v)) return "today";
  if (!("today" in v)) return "yesterday";
  return selectedIncomeDay ?? v.defaultIncomeDay ?? "today";
}
function flipIncomeDay(v) {
  selectedIncomeDay = incomeDay(v) === "today" ? "yesterday" : "today";
}
function metrics(v) {
  const cached = !v.demo && v.assetAt && now() - v.assetAt > 300;
  const tile = (label, val, sub, icoName, act = "", other = "") =>
    `<div class="card metric metric-${icoName}" ${act ? `role="button" tabindex="0" data-act="${act}"` : ""}><div class="spread"><small>${icon(icoName)}${label}</small>${other || (act === "flip" ? icon("flip") : "")}</div><div class="big">${val}</div><small>${sub}</small>${metricArt(icoName)}</div>`;
  let items = [];
  if ("total" in v || "balance" in v) {
    const both = "total" in v && "balance" in v;
    items.push(
      tile(
        ("total" in v ? "账号总资产" : "哈夫币余额") +
          (cached ? " · 缓存" : ""),
        amount("total" in v ? v.total : v.balance),
        both
          ? "余额 " + amount(v.balance)
          : v.assetAt
            ? time(v.assetAt).slice(5, 16)
            : "尚未同步",
        "coins",
      ),
    );
  }
  if ("today" in v || "yesterday" in v) {
    const both = "today" in v && "yesterday" in v,
      todayFace = incomeDay(v) === "today";
    items.push(
      tile(
        (todayFace ? "今日" : "昨日") + "净收益",
        money(todayFace ? v.today : v.yesterday),
        both
          ? (todayFace ? "切换至昨日" : "切换至今日") +
              '<span class="long"> · 北京时间</span>'
          : "北京时间",
        "chart",
        both ? "flip" : "",
      ),
    );
  }
  if (v.goal) {
    const g = progress(v.goal);
    items.push(
      tile(
        g.title,
        g.value,
        g.bar + g.hint,
        "goal",
        "detail",
        `<span class="hint up pct">${g.pct}</span>`,
      ),
    );
  } else if (v.third) {
    const [k, x] = v.third;
    items.push(
      tile(
        thirds[k],
        k === "count"
          ? x
          : k === "escape"
            ? x + "%"
            : k === "balance"
              ? amount(x)
              : money(x),
        "常规结算模式",
        "goal",
      ),
    );
  }
  return items.length ? `<div class="metrics">${items.join("")}</div>` : "";
}
function goalDetails(g) {
  const p = progress(g);
  return `<div class="spread"><h3>${esc(g.title)}</h3><span class="tag">${esc(g.cancel ? "已取消" : g.state)}</span></div>${p.bar}${dl([["目标类型", types[g.kind]], ["开始时间", time(g.start)], ["截止时间", g.end ? time(g.end) : "长期有效"], ["目标总额", amount(g.target, false, true)], ["已完成", amount(g.done, true, true)], [p.title, p.value], ["完成进度", p.pct], ...(g.closed ? [["归档时间", time(g.closed)]] : [])])}
 ${g.note ? `<p>${esc(g.note)}</p>` : ""}
 ${g.changes ? "<h3>目标调整</h3><div>" + g.changes.map((c) => pair(`${esc(c.note) || "金额调整"}<small>${time(c.at)} ${c.cents ? ` · ¥${(c.cents / 100).toFixed(2)} · 1 ∶ ${c.rate}` : ""}</small>`, money(c.amount, true))).join("") + "</div>" : ""}
 ${g.daily ? "<h3>每日结算</h3><div>" + (g.daily.map(([d, n, sum]) => pair(d + ` · ${n} 局`, money(sum, true))).join("") || blank("暂无计入对局")) + "</div>" : ""}
 ${g.basis?.length ? `<details><summary>归档依据 · ${g.basis.length} 局</summary>${g.basis.map(([, at, l, , n]) => pair(esc(l) + `<small>${time(at)}</small>`, money(n, true))).join("")}</details>` : ""}`;
}
const agents = new Map();
async function loadAgents() {
  try {
    const res = await fetch("/agents.json");
    const { data } = await res.json();
    for (const a of data) agents.set(a.id, a);
  } catch {
    /* The ledger still works without the portrait index. */
  }
}

let tipButton;
function closeWhy() {
  $("#why-tip")?.remove();
  tipButton?.removeAttribute("aria-describedby");
  tipButton?.setAttribute("aria-expanded", "false");
  tipButton = null;
}
document.addEventListener("click", (e) => {
  const button = e.target.closest(".why");
  const toggleOff = button === tipButton;
  closeWhy();
  if (!button || toggleOff) return;
  const tip = document.createElement("div");
  tip.id = "why-tip";
  tip.setAttribute("role", "tooltip");
  tip.textContent = button.dataset.reason;
  document.body.append(tip);
  tipButton = button;
  button.setAttribute("aria-expanded", "true");
  button.setAttribute("aria-describedby", tip.id);
  const r = button.getBoundingClientRect(),
    center = r.left + r.width / 2;
  const left = Math.max(
    10,
    Math.min(center - tip.offsetWidth / 2, innerWidth - tip.offsetWidth - 10),
  );
  tip.style.left = left + "px";
  tip.style.setProperty("--point", center - left + "px");
  const below = r.top < tip.offsetHeight + 14;
  tip.classList.toggle("below", below);
  tip.style.top = (below ? r.bottom + 6 : r.top - tip.offsetHeight - 6) + "px";
});
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") closeWhy();
});
window.addEventListener("resize", closeWhy);
window.addEventListener("scroll", closeWhy, true);
document.addEventListener(
  "error",
  (e) => {
    if (e.target.matches?.(".portrait img")) e.target.remove();
  },
  true,
);

function battleRows(rows) {
  const compact = innerWidth < 940;
  const body = rows
    .map((m) => {
      const a = agents.get(m.agent);
      const badge = m.escaped && m.gain >= 1000000 ? "<b>百万撤离</b>" : "";
      const status = m.included
        ? '<span class="counted">已计入</span>'
        : `<button class="why" type="button" aria-expanded="false" aria-label="未计入，查看原因" data-reason="${esc(m.why || "不符合当前计入规则。")}">未计入${icon("question")}</button>`;
      const bg = thumbs.get(m.thumb);
      const at = time(m.started ?? m.at)
        .slice(5, 16)
        .replace("-", "/");
      return `<tr class="${m.escaped ? "extracted" : "lost"}">
      <td class="agent"><div><span class="portrait">${icon("user")}${a ? `<img src="${esc(a.avatar2)}" referrerpolicy="no-referrer" alt="">` : ""}${badge}</span><strong>${esc(a?.name || (m.agent ? "未知" : "—"))}</strong></div></td>
      <td class="outcome">${flag(m.escaped ? "撤离成功" : "撤离失败", m.escaped ? "ok" : "bad")}</td>
      <td class="gross" title="${amount(m.gain, false, true)}">${amount(m.gain, false, !compact)}</td>
      <td class="gain">${money(m.net, !compact)}</td>
      <td class="kills">${m.kills ?? "—"}</td>
      <td class="duration">${m.seconds == null ? "—" : (Math.floor(m.seconds / 6) / 10).toFixed(1) + "分钟"}</td>
      <td class="counting">${status}</td>
      <td class="when" title="${m.started ? "开局" : "记录"}时间 · ${time(m.started ?? m.at)}（北京时间）">${at}</td>
      <td class="terrain">${bg ? `<img src="${bg}" alt="">` : ""}<span>${esc(m.map)}</span></td>
    </tr>`;
    })
    .join("");
  return `<table class="battle-table"><colgroup>${[13, 10, 11, 12, 8, 9, 10, 12, 15].map((w) => `<col style="width:${w}%">`).join("")}</colgroup><thead><tr>${["干员", "撤离结果", "收益", "净收益", "击败玩家", "时长", "是否计入", "北京时间", "地图"].map((h) => `<th>${h}</th>`).join("")}</tr></thead><tbody>${body}</tbody></table>${rows.length ? "" : blank("暂无战绩")}`;
}

function table(v, manage = false) {
  const rows = v.matches || [];
  if (!manage) return battleRows(rows);
  const body = rows
    .map((m, i) => {
      const state = m.unknown
        ? "待识别"
        : m.excluded
          ? m.map.includes("纵横")
            ? "巅峰赛"
            : "已排除"
          : m.included
            ? "已计入"
            : "未计入";
      const status = !m.excluded
        ? `<select aria-label="调整第${i + 1}局" data-index="${i}">${[
            ["auto", "自动 · " + state],
            ["yes", "手动计入"],
            ["no", "手动排除"],
          ]
            .map(
              ([k, l]) =>
                `<option value="${k}" ${(m.manual == null ? "auto" : m.manual ? "yes" : "no") === k ? "selected" : ""}>${l}</option>`,
            )
            .join("")}</select>`
        : `<span class="state ${m.excluded ? "purple" : m.included ? "" : "off"}">${state}</span>`;
      return `<tr><td>${time(m.at).slice(5)}</td><td><div class="map-name">${thumbs.has(m.thumb) ? `<img alt="" width="42" height="28" src="${thumbs.get(m.thumb)}">` : ""}<span>${esc(m.map).replace("-", " · ")}</span></div></td><td class="${m.escaped ? "up" : "muted"}">${m.escaped ? "成功" : "失败"}</td><td title="${amount(m.gain, false, true)}">${amount(m.gain, false, true)}</td><td class="gain">${money(m.net, true)}</td><td>${status}</td></tr>`;
    })
    .join("");
  return `<table><thead><tr><th>北京时间</th><th>地图</th><th>撤离</th><th>收益</th><th>净收益</th><th>计入状态</th></tr></thead><tbody>${body}</tbody></table>${rows.length ? "" : blank("暂无战绩")}`;
}
// Bind to the pager itself so ordinary page gestures stay native. A touch
// that starts on a busy/disabled arrow must never activate its replacement.
export function bindPagerTaps() {
  const bar = $(".pager");
  if (!bar) return;
  let tap;
  const cancel = () => {
    tap = null;
  };
  const moved = (t) =>
    t.identifier !== tap.id ||
    Math.hypot(t.clientX - tap.x, t.clientY - tap.y) > 10;
  bar.addEventListener(
    "touchstart",
    (e) => {
      const button = e.target.closest("button[data-act]");
      const t = e.touches[0];
      tap =
        button && e.touches.length === 1
          ? {
              button,
              enabled: !button.disabled,
              id: t.identifier,
              x: t.clientX,
              y: t.clientY,
            }
          : null;
    },
    { passive: true },
  );
  bar.addEventListener(
    "touchmove",
    (e) => {
      if (tap && (e.touches.length !== 1 || moved(e.touches[0]))) cancel();
    },
    { passive: true },
  );
  bar.addEventListener("touchcancel", cancel);
  bar.addEventListener(
    "touchend",
    (e) => {
      if (!tap) return;
      const { button, enabled } = tap;
      const single =
        !e.touches.length &&
        e.changedTouches.length === 1 &&
        !moved(e.changedTouches[0]);
      cancel();
      if (!single || !e.cancelable || e.defaultPrevented) return;
      // Suppress Safari's native double-tap and synthesized click together.
      e.preventDefault();
      if (enabled && button.isConnected && !button.disabled) button.click();
    },
    { passive: false },
  );
}

function pager(v, page, size) {
  const pages = Math.max(1, Math.ceil(v.count / size));
  return `<div class="pager"><button class="ico" data-act="prev" aria-label="上一页" ${page <= 1 ? "disabled" : ""}>${icon("prev")}</button><span>第 ${page} / ${pages} 页 · 共 ${v.count} 局</span><button class="ico" data-act="next" aria-label="下一页" ${page >= pages ? "disabled" : ""}>${icon("next")}</button></div>`;
}
export {
  types,
  thirds,
  incomeDay,
  metrics,
  flipIncomeDay,
  goalDetails,
  progress,
  loadAgents,
  tipButton,
  closeWhy,
  table,
  pager,
};
