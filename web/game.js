import {
  $,
  btn,
  icon,
  card,
  flag,
  dl,
  head,
  input,
  link,
  esc,
  dt,
  time,
  now,
  renewalTime,
  terrainArt,
} from "./ui.js";
export function connection(me) {
  if (me.verify) return ["等待安全验证", "alert"];
  if (!me.online) return [me.identity ? "授权已断开" : "待绑定", "idle"];
  if (me.stats.expired) return ["授权已过期", "bad"];
  if (me.stats.ok === false) return ["同步异常", "alert"];
  return ["已授权", "ok"];
}
export function accountAction(me) {
  if (me.verify) return btn(icon("shield") + "安全验证", "verify", "primary");
  if (!me.online || me.stats.expired)
    return btn(
      icon("qr") + (me.identity ? "原 QQ 重新授权" : "扫码绑定 QQ"),
      "qr",
      "primary",
    );
  return btn(icon("sync") + "同步战绩", "sync", "primary");
}
function webSessionPanel(s) {
  const w = s.web,
    check = w?.check;
  if (!check?.at) return "";
  const span = (seconds) =>
    !seconds ? "—" : seconds % 60 ? seconds + " 秒" : seconds / 60 + " 分钟";
  return card(
    "WeGame 网页会话",
    dl([
      [
        "网页检查",
        [
          check.result,
          check.http && "HTTP " + check.http,
          check.code != null && "result=" + check.code,
        ]
          .filter(Boolean)
          .join(" · "),
      ],
      ["检查时间", time(check.at)],
      ["业务票响应", check.change || "未确认"],
      [
        "战绩请求携带业务票",
        check.sent == null ? "未确认" : check.sent ? "是" : "否",
      ],
      ["业务会话起点", time(check.init)],
      ["接口返回的刷新间隔", span(check.refresh)],
      ["接口返回的有效时长", span(check.valid)],
      [
        "业务票 Cookie 到期",
        w.cookieDeadline ? time(w.cookieDeadline) : "未提供",
      ],
    ]) +
      "<small>以上为最近检查记录。实际授权状态以角色和战绩查询结果为准。</small>",
  );
}
let gameTab = "log";
function gameDetails(me) {
  const r = me.renewal,
    s = me.stats;
  const elapsed = Math.max(0, Math.floor((now() - (s.login || now())) / 60));
  const tabs = [
    ["log", "维护记录"],
    ...(me.online ? [["auth", "授权详情"]] : []),
    ...(s.web?.check?.at ? [["web", "网页会话"]] : []),
  ];
  if (!tabs.some(([key]) => key === gameTab)) gameTab = "log";
  const display =
    gameTab === "web"
      ? webSessionPanel(s)
      : gameTab === "auth"
        ? `<div class="authFacts">
    ${dl([
      [
        "本次登录时长",
        s.login
          ? Math.floor(elapsed / 60) + " 小时 " + (elapsed % 60) + " 分钟"
          : "—",
      ],
      ["最近成功换票", time(s.refreshed)],
      ["主票 Cookie 到期", s.deadline ? time(s.deadline) : "未提供"],
    ])}
    ${dl([
      ["上次检查结果", s.check || "暂无记录"],
      ["维护成功 / 失败", r.counts[1] + " / " + (r.counts[0] - r.counts[1])],
    ])}
    </div>${me.verify ? "" : `<div class="manualAuth"><small>自动维护会复用有效授权，确认失效后换票。立即换票会重新登录，与检查授权共用 60 秒冷却。</small>${btn(icon("sync") + "立即换票", "auth-refresh", "tiny")}</div>`}`
        : `<div class="gameLog">${r.logs.map(([at, , kind, ok, msg]) => `<div><time>${time(at)}</time><strong>${esc(kind)}</strong>${flag(ok ? "成功" : "失败", ok ? "ok" : "bad")}<span>${esc(msg)}</span></div>`).join("") || "<small>暂无维护记录，系统完成首次授权检查后会在这里显示结果。</small>"}</div>`;
  return `<section class="card gameDetails"><div class="detailBar" role="group" aria-label="授权信息">${tabs.map(([key, title]) => `<button type="button" aria-pressed="${key === gameTab}" data-act="gameTab:${key}">${title}</button>`).join("")}</div>${display}</section>`;
}
export function gamePage(me, view) {
  const q = me.identity,
    s = me.stats,
    r = me.renewal,
    [label, tone] = connection(me);
  const active = me.online && !s.expired && !me.verify;
  const hint = me.verify
    ? "请完成安全验证，随后将继续同步。"
    : !q
      ? "用手机 QQ 扫码并核对角色。每个账本只能绑定一个 QQ。"
      : !me.online || s.expired
        ? "请用原 QQ 重新授权，已有对局和目标会保留。"
        : "";
  const role = `<section class="connection card">${terrainArt()}
    <div class="roleTitle"><span class="gameIcon">${icon("game")}</span>
    <div><small>WeGame · 三角洲行动</small><div class="row"><h2>${esc(q?.name || "连接游戏账号")}</h2>${flag(label, tone)}</div>
    ${q ? `<div class="roleMeta"><span>QQ ${esc(q.masked)}</span>${me.asset?.level != null ? `<span>等级 ${esc(me.asset.level)}</span>` : ""}<span>最近授权 ${time(q.at)}</span></div>` : ""}</div></div>
    ${hint ? `<p>${hint}</p>` : ""}
    <div class="actions">${accountAction(me)}${active ? btn("原 QQ 重新授权", "qr", "secondary") : ""}${me.online ? btn("退出游戏授权", "disconnect", "ghost tiny") : ""}</div>
  </section>`;
  const syncTime = active
    ? s.limitedUntil > now()
      ? "暂时受限"
      : "进入页面时检查"
    : "已暂停";
  const task = (
    name,
    title,
    action,
    subtitle,
    plan,
    pairs,
  ) => `<section class="card task ${name}Task">
    <div class="spread"><h2>${icon(name === "auth" ? "shield" : "sync")}${title}</h2>${action}</div>
    <div class="plan"><small>${subtitle}</small><strong>${esc(plan)}</strong></div>
    ${dl(pairs)}</section>`;
  const tasks = me.online
    ? `<div class="taskPair">
    ${task(
      "sync",
      "战绩同步",
      link("/dashboard/matches", "查看对局 " + icon("arrow"), "ghost tiny"),
      "自动同步",
      syncTime,
      [
        ["最近成功同步", time(me.lastSuccess)],
        ["同步条件", "距上次成功同步超过 30 分钟"],
        ["同步结果", s.reason || "暂无记录"],
        [
          "资产更新",
          me.asset?.at && s.assetStatus === "已更新"
            ? time(me.asset.at)
            : s.assetStatus || time(me.asset?.at),
        ],
      ],
    )}
    ${task(
      "auth",
      "授权维护",
      me.verify
        ? flag("等待验证", "alert")
        : btn("检查授权", "auth-check", "tiny"),
      "下次授权检查",
      renewalTime(r.queue[0]),
      [
        ["最近检查", time(s.checked)],
        ["检查结果", s.check || "暂无记录"],
        ["检查频率", "全天 · 每 " + r.interval + " 分钟"],
        ["连续失败", (r.queue[0]?.failures || 0) + " 次"],
      ],
    )}
  </div>`
    : "";
  const limit = Math.min(view.goal?.start ?? now(), now());
  const range = `<form id="range" class="card">
    <div><h2>${icon("calendar")}战绩范围 <span>${view.count} 局</span></h2>
    <p>从所选时间开始统计。调整后可手动同步历史对局。</p></div>
    <div class="rangeFields">${input("first", "统计开始时间（北京时间）", dt(me.first), "datetime-local", `required min="${dt(1609459200)}" max="${dt(limit)}"`)}
    <button type="submit" class="primary" disabled>保存范围</button></div>
    <div role="alert" class="empty error"></div>
    </form>`;
  return (
    head(
      "游戏账号",
      '<small class="clockInfo">' + icon("clock") + " 北京时间</small>",
    ) +
    role +
    tasks +
    range +
    (me.online || r.logs.length ? gameDetails(me) : "")
  );
}
export function selectGameTab(me, key) {
  gameTab = key;
  $(".gameDetails").outerHTML = gameDetails(me);
  $('.gameDetails [aria-pressed="true"]').focus({ preventScroll: true });
}
export function rangeChanged(el, view) {
  const f = el.form,
    dirty = el.value !== el.defaultValue;
  if (dirty) f.dataset.dirty = "true";
  else delete f.dataset.dirty;
  f.querySelector("button").disabled = !dirty || !el.validity.valid;
  f.querySelector(".error").textContent = el.validity.valid
    ? ""
    : el.validity.rangeOverflow && view.goal?.start < now()
      ? "开始时间不能晚于当前目标的开始时间 " + time(view.goal.start)
      : "请选择有效的历史时间。";
}
