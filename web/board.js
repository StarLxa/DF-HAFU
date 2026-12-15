import {
  icon,
  mark,
  btn,
  ico,
  blank,
  esc,
  time,
  amount,
  money,
  bj,
} from "./ui.js";
import { types, thirds, incomeDay, progress, table, pager } from "./ledger.js";

let days = 7,
  daily = false,
  expanded = false;
export function balances(v) {
  const field = (title, value, hint = "") =>
    `<span title="${esc(hint)}"><small>${title}</small><strong>${value}</strong></span>`;
  const at = v.assetAt
    ? "资产更新于 " + time(v.assetAt) + "（北京时间）"
    : "尚未同步";
  const fields = [];
  if ("total" in v) fields.push(field("账号总资产", amount(v.total), at));
  if ("balance" in v) fields.push(field("哈夫币余额", amount(v.balance), at));
  if ("today" in v || "yesterday" in v) {
    const today = incomeDay(v) === "today";
    const income = field(
      today ? "今日净收益" : "昨日净收益",
      money(today ? v.today : v.yesterday),
      "北京时间",
    );
    fields.push(
      "today" in v && "yesterday" in v
        ? btn(income + icon("flip"), "flip", "flipDay")
        : income,
    );
  }
  return fields.length
    ? `<div class="metrics balances">${fields.join("")}</div>`
    : "";
}

// A small topographic illustration, independent of the earnings plot.
function summitArt() {
  const p = (x, y) => x.toFixed(1) + " " + y.toFixed(1);
  const height = (x, d) => {
    const ridge = (peak, w, h) => h * Math.exp(-(((x - peak) / w) ** 2));
    const shift = x + d * 44;
    const peak = Math.max(0, 1 - Math.abs(shift - 292) / 103);
    const h =
      peak * 82 +
      ridge(240, 72, 27) +
      ridge(390, 36, 48) +
      ridge(141, 42, 28) +
      ridge(60, 40, 16);
    return (
      162 +
      d * 45 -
      h * (1 - d * 0.74) +
      (Math.sin(x * 0.067 + d * 5) * 6 +
        Math.sin(x * 0.166 + d * 6) * 3 +
        Math.sin(x * 0.36 + d * 8) * 1.7) *
        (1 - d * 0.5)
    );
  };
  let lines = "";
  for (let i = 0; i < 31; i++) {
    const d = i / 30;
    const row = Array.from({ length: 101 }, (_, j) =>
      p(j * 4, height(j * 4, d)),
    ).join(" ");
    lines += `<path d="M${row}" stroke-opacity="${0.66 - d * 0.51}"/>`;
  }
  for (let i = 0; i <= 62; i++) {
    const row = Array.from({ length: 16 }, (_, j) => {
      const d = j / 15,
        x = i * 6.8 + (i * 6.8 - 292) * d * 0.36 - 44 * d;
      return p(x, height(x, d));
    }).join(" ");
    lines += `<path d="M${row}" stroke-opacity=".2"/>`;
  }
  const top = height(292, 0);
  return `<svg class="summit" viewBox="0 0 400 200" fill="none" aria-hidden="true">
    <defs>
      <radialGradient id="sky"><stop stop-color="#4af5c8" stop-opacity=".21"/><stop offset="1" stop-color="#1cf9bc" stop-opacity="0"/></radialGradient>
      <pattern id="mesh" width="24" height="24" patternUnits="userSpaceOnUse"><path d="M0 24V0H24" stroke="#92ffe8" stroke-opacity=".08"/><circle r="1" fill="#acffee" opacity=".35"/></pattern>
    </defs>
    <path fill="url(#mesh)" d="M0 0H400V200H0Z"/>
    <ellipse cx="285" cy="85" rx="146" ry="96" fill="url(#sky)"/>
    <g stroke="#52e8c3" stroke-width=".76" stroke-linejoin="round">${lines}</g>
    <g transform="translate(292 ${top})" stroke="#7bffda">
      <ellipse rx="11" ry="4" opacity=".58"/><ellipse rx="18" ry="7" opacity=".24"/>
      <circle r="2.2" fill="#ddfff4"/><path d="M0 0V-29" stroke-width="1.6"/>
      <path d="M1-28Q7-31 13-28T25-28L21-22 25-16Q19-13 13-16T1-16Z" stroke="none" fill="#62f5bd"/>
    </g>
  </svg>`;
}
let summit;
function objective(g) {
  const p = progress(g),
    done = g.done,
    reached = done != null && done >= g.target;
  const pct = done == null ? "—" : p.pct;
  const remaining =
    done == null
      ? p.title
      : reached
        ? done === g.target
          ? "已完成"
          : "超出 " + amount(done - g.target)
        : "还差 " + amount(g.target - done);
  const caption =
    g.kind === "net"
      ? "已计入 " + g.count + " 局"
      : g.sampleAt
        ? "采样于 " + time(g.sampleAt).slice(5, 16)
        : "待同步";
  const deadline = g.end ? time(g.end).slice(0, 10) + " 截止" : "";
  return `<button type="button" class="objective card" data-act="detail" aria-label="${esc(g.title)}，${g.state}，${remaining}，查看目标明细">
    ${(summit ??= summitArt())}
    <span class="objectiveHead"><strong>${esc(g.title)}</strong><span class="stateTag">${esc(g.state)}</span><span class="goalLink">详情 ${icon("next")}</span></span>
    <span class="goalValues"><strong class="${done < 0 ? "down" : ""}">${amount(done)}</strong><span>/</span>${amount(g.target)}</span>
    <span class="goalMeta" title="按账本的目标规则统计">${types[g.kind]} <i></i> ${caption}${deadline ? `<span> · ${deadline}</span>` : ""}</span>
    <span class="completion"><span class="track"><i style="width:${Math.min(100, Math.max(0, (done / g.target) * 100))}%"></i></span>
      <span class="completionText"><b>${remaining}</b><strong>${pct}</strong></span></span>
  </button>`;
}
function extra([k, x]) {
  const value =
    k === "count"
      ? x + " 局"
      : k === "escape"
        ? x + "%"
        : k === "balance"
          ? amount(x)
          : money(x);
  return `<div class="objective card extra">${(summit ??= summitArt())}<h2>${thirds[k]}</h2><strong>${value}</strong><small>常规结算模式 · 北京时间</small></div>`;
}
function series(v) {
  const data = new Map(v.trend.map(([key, net, n]) => [key, { net, n }]));
  let total = 0;
  return Array.from({ length: days }, (_, i) => {
    const date = bj(v.day - (days - i - 1) * 86400).slice(0, 10);
    const { net, n } = data.get(date) || { net: 0, n: 0 };
    total += net;
    return {
      date: date.slice(5).replace("-", "/"),
      net,
      n,
      total,
      value: daily ? net : total,
    };
  });
}
function plot(points) {
  const values = points.map((d) => d.value);
  const max = Math.max(0, ...values),
    min = Math.min(0, ...values);
  const spread = max - min || 1;
  const base = 10 ** Math.floor(Math.log10(spread / 3));
  const step = Math.max(
    1,
    Math.ceil(
      [1, 1.5, 2, 2.5, 3, 4, 5, 6, 8, 10].find((k) => k * base >= spread / 3) *
        base,
    ),
  );
  const upper = max === min ? step : Math.ceil(max / step) * step,
    lower = max === min ? -step : Math.floor(min / step) * step;
  const x = (i) => (daily ? ((i + 0.5) * 100) / days : (i * 100) / (days - 1)),
    y = (n) => (100 * (upper - n)) / (upper - lower);
  const ticks = Array.from(
    { length: Math.round((upper - lower) / step) + 1 },
    (_, i) => upper - i * step,
  );
  const line = points
    .map(({ value }, i) => {
      if (!i) return "M0 " + y(value);
      const span = (100 / (days - 1)) * 0.38;
      return `C${x(i - 1) + span} ${y(values[i - 1])} ${x(i) - span} ${y(value)} ${x(i)} ${y(value)}`;
    })
    .join("");
  const color = points.at(-1).total < 0 ? "var(--coral)" : "var(--mint)";
  const axis = ticks
    .map(
      (n) =>
        `<span class="gridLine" style="top:${y(n)}%"><span>${amount(
          Math.round(n),
          false,
        )
          .replace(/\.0+(?=[BMK])/, "")
          .replace(/(\.\d)0(?=[BMK])/, "$1")}</span></span>`,
    )
    .join("");
  const path = daily
    ? points
        .map(
          ({ net }, i) =>
            `<i class="dayBar ${net < 0 ? "loss" : ""}" style="left:${x(i)}%;top:${Math.min(y(0), y(net))}%;height:${Math.abs(y(net) - y(0))}%"></i>`,
        )
        .join("")
    : `<svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true"><defs><linearGradient id="incomeFill" x2="0" y2="1"><stop stop-color="currentColor" stop-opacity=".29"/><stop offset="1" stop-color="currentColor" stop-opacity=".015"/></linearGradient></defs><path d="${line}L100 100H0Z" fill="url(#incomeFill)"/><path d="${line}" stroke="currentColor" stroke-width="2.4" vector-effect="non-scaling-stroke" fill="none"/></svg>`;
  const nodes = points
    .map(({ date, net, n, total, value }, i) => {
      const tick =
        days === 7 ||
        i === 0 ||
        i === days - 1 ||
        (i % (days === 14 ? 2 : 5) === 0 && i < days - 2);
      const label = n
        ? amount(net, true, true) + " · " + n + " 局"
        : "无常规对局";
      const width = 100 / (daily ? days : days - 1);
      const left = Math.max(0, x(i) - width / 2),
        right = Math.min(100, x(i) + width / 2);
      return `<span class="sample" tabindex="0" role="img" aria-label="${date} 当日 ${label}，累计 ${amount(total, true, true)}" style="left:${left}%;width:${right - left}%;--x:${((x(i) - left) * 100) / (right - left)}%;--y:${y(value)}%;--shift:-${x(i)}%">
      <i></i>${tick ? `<small>${date}</small>` : ""}
      <span class="readout"><b>${date}</b> · ${n + " 局"}<br>当日 ${n ? money(net, true) : "—"}<br>累计 ${money(total, true)}</span>
    </span>`;
    })
    .join("");
  return `<div class="earnPlot ${daily ? "bars" : "line"}" data-days="${days}" style="--series:${color};--days:${days}">${axis}${path}${nodes}</div>`;
}
function chart(v) {
  const points = series(v),
    total = points.at(-1).total;
  return `<section class="card earnings">
    <div class="earnHead"><button type="button" data-act="chartMode" class="chartMode" title="按北京时间统计常规对局，不含巅峰赛。点击切换${daily ? "累计" : "每日"}净收益">${icon(daily ? "chart" : "line")}${daily ? "每日净收益" : "累计净收益"}${icon("flip")}</button>
      <strong title="近 ${days} 天合计 ${amount(total, true, true)}">${daily ? "<small>合计</small> " : ""}${money(total)}</strong>
      <div class="durations" role="group" aria-label="收益时间范围">${[7, 14, 30].map((n) => `<button type="button" data-act="days:${n}" aria-pressed="${days === n}">${n} 天</button>`).join("")}</div>
    </div>
    ${points.some((p) => p.n) ? plot(points) : `<div class="noTrend">${icon("chart")}近 ${days} 天暂无常规对局</div>`}
  </section>`;
}

function summary(v) {
  const first = v.goal ? objective(v.goal) : v.third ? extra(v.third) : "";
  if (!first && !v.trend) return "";
  return `<div class="summaryBand">${first}${v.trend ? chart(v) : ""}</div>`;
}

export function board(v, page, size) {
  const panels = summary(v),
    info = balances(v);
  const identity = `<div class="row"><a class="ledgerMark" href="/" aria-label="HAFU 首页">${mark}</a><h1>${esc(v.title)}</h1>${v.demo ? '<span class="tag">示例</span>' : ""}${v.uid ? `<small class="mono">UID ${v.uid}</small>` : ""}${v.nickname ? `<small class="nickname">${esc(v.nickname)}</small>` : ""}</div>`;
  const sync = v.sync ? btn(icon("sync") + "同步", "sync", "tiny") : "";
  const header = `<header class="bar">${identity}${info}<div class="actions">${!v.matches ? sync : ""}<a class="ico btn ghost" href="/dashboard" aria-label="我的后台" title="我的后台">${icon("gear")}</a></div></header>`;
  const focus = expanded && panels && v.matches;
  const records = v.matches
    ? `<section class="card matches"><div class="spread">
    <h2>${icon("rows")}对局记录<small>${v.count} 局</small></h2>
    <div class="actions">${v.required ? btn("安全验证", "verify", "tiny") : ""}${sync}${panels ? ico(focus ? "shrink" : "expand", "focusRecords", focus ? "恢复概览" : "展开对局记录") : ""}</div>
  </div><div class="bodyrows">${table(v)}</div>${pager(v, page, size)}</section>`
    : "";
  return `<main class="ledger wrap board${focus ? " recordsOnly" : ""}">${header}${!v.matches && v.required ? btn("完成 WeGame 安全验证", "verify", "tiny") : ""}${panels}${records}${!panels && !records && !info ? blank("该主页暂未开放数据") : ""}</main>`;
}
export function switchChart(v, range) {
  if (range) days = Number(range);
  else daily = !daily;
  document.querySelector(".earnings").outerHTML = chart(v);
  document
    .querySelector(range ? ".durations [aria-pressed=true]" : ".chartMode")
    .focus({ preventScroll: true });
}
export function toggleRecords() {
  expanded = !expanded;
}
