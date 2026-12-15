import {
  types,
  thirds,
  metrics,
  flipIncomeDay,
  goalDetails,
  progress,
  loadAgents,
  tipButton,
  closeWhy,
  table,
  pager,
} from "./ledger.js";
import {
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
} from "./ui.js";
import { adminSettings, updateSettings } from "./platform.js";
import {
  gamePage,
  selectGameTab,
  connection,
  accountAction,
  rangeChanged,
} from "./game.js";
import { createSync } from "./sync.js";
import thumbs from "/maps.js";
let timer,
  me,
  view,
  page = 1,
  size = 12,
  history = [],
  adminData,
  filter = "",
  dateFilter = "",
  polling,
  qrKey = "",
  authState = {},
  challenge = {},
  liveName = "";
function toast(t) {
  $("#toast").textContent = t;
  clearTimeout(timer);
  timer = setTimeout(() => ($("#toast").textContent = ""), 3600);
}
function pop(label, html) {
  modal.innerHTML = `<div class="spread"><h2>${esc(label)}</h2>${ico("close", "close", "关闭")}</div><div class="stack">${html}<div id="modalError" class="error empty"></div></div>`;
  if (!modal.open) modal.showModal();
}
modal.addEventListener("close", () => {
  clearTimeout(polling);
  if (qrKey) {
    api("cancel", { sessionId: qrKey }).catch(() => {});
    qrKey = "";
  }
});
function chart() {
  const d =
    "M0 124L19 118 35 121 51 106 68 110 84 97 102 103 121 93 136 79 152 87 170 75 187 66 205 82 222 77 241 92 263 78 280 61 300 69 317 48 332 53 348 43 365 57 380 50 396 35 414 41 430 25 446 32 462 14 481 22 498 11";
  return `<svg viewBox="0 0 510 150" preserveAspectRatio="none" class="chart"><defs><linearGradient id="area" x1="0" x2="0" y1="0" y2="1"><stop stop-color="#4deac4" stop-opacity=".36"/><stop offset="1" stop-color="#4deac4" stop-opacity=".01"/></linearGradient></defs><path d="M0 20H510M0 60H510M0 100H510M0 140H510" stroke="#293e46" stroke-dasharray="4 5"/><path d="${d}V145H0Z" fill="url(#area)"/><path class="path" d="${d}" fill="none" stroke="#5cf2c7" stroke-linejoin="round" stroke-width="2.6" pathLength="1"/><circle cx="498" cy="11" r="11" fill="#57eec429"/><circle cx="498" cy="11" r="4.4" fill="#8dffde"/></svg>`;
}
async function home() {
  const a = await api("home"),
    cta = a.login
      ? link("/dashboard", "进入后台 " + icon("arrow"), "primary")
      : link("/register", "创建我的账本 " + icon("arrow"), "primary");
  root.innerHTML = `<div class="wrap landing"><header class="bar">${brand}<div class="nav"><a href="#features">功能介绍</a><a href="#help">使用帮助</a><a href="/u/demo">示例账本</a></div><div class="actions">${a.login ? cta : link("/login", "登录", "ghost") + link("/register", "免费注册", "primary")}</div></header>
 ${a.notice ? `<p class="banner">${esc(a.notice)}</p>` : ""}
 <main class="hero">${terrainArt()}<div><span class="eyebrow"><i class="dot"></i> 三角洲行动 · 个人战绩账本</span><h1>每一局，<br><em>都算得清。</em></h1><p>同步 WeGame 战绩，查看逐局盈亏、哈夫币余额和目标进度。</p><div class="actions">${cta}${link("/u/demo", "查看示例")}</div></div>
 <div class="visual"><div class="card preview stack"><div class="spread"><h2>赛季收益概览</h2><small>示例数据 · 近 30 天</small></div><div><small>累计净收益</small><div class="big up">+68.42M</div></div>${chart()}<div class="three line"><div><small>账号总资产</small><strong>1.02B</strong></div><div><small>对局次数</small><strong>146</strong></div><div><small>撤离率</small><strong>68.5%</strong></div></div></div><div class="callout"><span class="badge">${icon("goal")}</span><div><small>目标进度</small><strong>68.42 <span class="muted">/ 100 M</span></strong></div></div></div></main>
 <section id="features" class="features"><div class="eyebrow">01 / Features</div><h2>从每一局，到整个赛季</h2><div class="grid">${[
   ["sync", "战绩同步", "通过手机 QQ 授权 WeGame，按北京时间更新对局。"],
   ["coins", "资产追踪", "分开查看账号总资产与哈夫币余额，过期缓存有标记。"],
   ["chart", "盈亏分析", "区分带出收益与实际净收益，单独标注巅峰赛。"],
   ["goal", "阶段目标", "三种目标自由选择，达成后可归档或继续累计。"],
   ["globe", "独立主页", "一个用户名、两个可选别名，分享同一份账本。"],
   ["lock", "隐私控制", "按需隐藏金额与战绩，也可设置独立的访问密码。"],
 ]
   .map(
     ([i, t, d]) =>
       `<article class="card"><span class="badge">${icon(i)}</span><h3>${t}</h3><p>${d}</p></article>`,
   )
   .join("")}</div></section>
 <section id="help" class="faq"><div class="eyebrow">02 / FAQ</div><h2>使用帮助</h2>${[
   [
     "怎么开始记录？",
     "注册后进入游戏账号页扫码。核对角色和统计开始时间，再确认绑定。每个账号只能绑定一个 QQ。",
   ],
   [
     "哪些收益会计入目标？",
     "只有你勾选的普通结算模式和手动计入的对局。纵横巅峰赛与未识别模式保留原始记录，不参与收益统计。",
   ],
   [
     "可以不公开吗？",
     "新主页默认私密。在主页设置中可以开放访问、添加别名，或设置独立的访问密码。",
   ],
   [
     "可以找回密码吗？",
     "可通过两道密保问题，或重新授权已绑定的 QQ 找回。请妥善保存答案。",
   ],
 ]
   .map(([t, d]) => `<details><summary>${t}</summary><p>${d}</p></details>`)
   .join("")}</section>
 <footer class="spread footer">${brand}<small>Beta 2.2 · 独立第三方工具，与游戏官方无隶属关系</small><div class="actions">${btn("服务条款", "terms", "ghost tiny") + btn("隐私说明", "privacy", "ghost tiny")}</div></footer></div>`;
}
const username = input(
  "name",
  "用户名",
  "",
  "text",
  'required autocomplete="username" maxlength="24" pattern="[a-zA-Z0-9_\\-]{2,24}" placeholder="2–24 位英文、数字、短横线或下划线"',
);
const pass = (key = "current", label = "当前密码", newPass = false) =>
  input(
    key,
    label,
    "",
    "password",
    `required autocomplete="${newPass ? "new-password" : "current-password"}" ${newPass ? 'minlength="8"' : ""}`,
  );
const newPass = () =>
  pass("password", "新密码 · 至少 8 个字符", true) +
  pass("repeat", "确认密码", true);
const qs = () =>
  [1, 2]
    .map(
      (i) =>
        `<label>密保问题 ${i}<input name="q${i}" list="options" required maxlength="100" placeholder="选择预设问题或输入自定义问题"></label>${input("a" + i, "答案", "", "password", 'required minlength="2" autocomplete="off"')}`,
    )
    .join("") +
  `<datalist id="options"><option value="你第一次使用的游戏昵称是什么？"><option value="你最喜欢的一本书是什么？"><option value="你童年最喜欢的动画是什么？"><option value="你最喜欢的虚拟角色是谁？"></datalist><small>请使用两个不同的问题及不易猜到的答案，答案忽略大小写和首尾空格。</small>`;
function authPage(title, body) {
  root.innerHTML = `<div class="wrap"><header class="bar">${brand}${link("/", "返回首页", "ghost")}</header><main class="authpage"><div class="art"><span class="eyebrow">哈夫克账本</span><h1>每一局，<br>都算得清。</h1><p>从单局收益到赛季目标，查看你的行动记录。</p>${terrainArt()}</div><section class="card authcard stack"><h1>${esc(title)}</h1>${body}</section></main></div>`;
}
async function auth() {
  if (path === "/login") {
    try {
      await api("me");
      location.replace("/dashboard");
      return;
    } catch {}
    authPage(
      "欢迎回来",
      form(
        "login",
        username +
          pass("password", "登录密码") +
          '<div class="spread"><small>本机保持登录 30 天</small><a class="link" href="/forgot">找回密码</a></div>',
        "登录",
      ) + '<p>还没有账号？ <a href="/register" class="link">立即注册</a></p>',
    );
  } else if (path === "/register") {
    const { signup } = await api("home");
    authPage(
      "创建你的账本",
      signup
        ? form(
            "register",
            `<small>第 1 步 / 共 2 步 · 用户名注册后不可修改。</small>${username}<div class="hint" id="available"></div>${input("title", "主页标题（可选）", "", "text", 'maxlength="48" placeholder="默认使用 用户名的三角洲账本"')}${newPass()}`,
            "下一步 · 设置密保",
          ) + '<p>已有账号？ <a href="/login" class="link">登录</a></p>'
        : blank("暂未开放注册"),
    );
  } else {
    challenge = await api("challenge");
    authPage(
      "找回密码",
      form(
        "forgot",
        username +
          select("method", "验证方式", {
            answers: "两个密保问题",
            qq: "已绑定的 QQ",
          }) +
          `<div class="pair">${input("answer", "图形验证码", "", "text", 'required inputmode="numeric" maxlength="6"')}<button type="button" data-act="captcha" class="ghost" title="换一张"><img src="${challenge.image}" alt="数字验证码"></button></div>`,
        "开始验证",
      ) + link("/login", "返回登录", "ghost"),
    );
  }
}

let generation = 0,
  shown = false;
async function publicPage() {
  const gen = ++generation;
  liveName = decodeURIComponent(path.slice(3));
  const get = () =>
    api("view", { name: liveName, page, size, entry: sync.entry });
  try {
    const v = await get();
    if (gen !== generation) return;
    closeWhy();
    view = v;
    page = v.page || 1;
    document.title = v.title + " · HAFU";
    root.innerHTML = `<main class="ledger wrap"><header class="bar"><div class="row"><a class="ledgerMark" href="/" aria-label="HAFU 首页">${mark}</a><h1>${esc(v.title)}</h1>${v.demo ? '<span class="tag">示例</span>' : ""}${v.uid ? `<small class="mono">UID ${v.uid}</small>` : ""}</div><div class="actions">${v.nickname ? `<small>${esc(v.nickname)}</small>` : ""}${v.sync && !v.matches ? btn(icon("sync") + "同步", "sync", "tiny") : ""}<a class="ico btn ghost" href="/dashboard" aria-label="我的后台" title="我的后台">${icon("gear")}</a></div></header>
 ${v.required ? btn("完成 WeGame 安全验证", "verify", "tiny") : ""}
 ${metrics(v)}${v.matches ? `<section class="card matches"><div class="spread"><h2>${icon("rows")}对局明细</h2>${v.sync ? btn(icon("sync") + "同步", "sync", "tiny") : "<small>北京时间</small>"}</div><div class="bodyrows">${table(v)}</div>${pager(v, page, size)}</section>` : !metrics(v) ? blank("该主页暂未开放数据") : ""}</main>`;
    const box = $(".bodyrows");
    if (box) {
      const available =
          box.clientHeight - box.querySelector("thead").offsetHeight,
        next = Math.max(
          1,
          Math.floor(available / (innerWidth < 760 ? 82 : 62)),
        );
      const actual = Math.min(60, next);
      box.style.setProperty("--rh", Math.floor(available / actual) + "px");
      if (actual !== size) {
        size = actual;
        const data = await get();
        if (gen !== generation) return;
        view = data;
        page = data.page || 1;
        box.innerHTML = table(data);
        $(".pager").outerHTML = pager(data, page, size);
      }
    }
    sync.render(view);
    if (
      view.required &&
      !sync.busy &&
      !shown &&
      document.visibilityState === "visible"
    ) {
      shown = true;
      verify().catch(error);
    }
    if (!view.required) shown = false;
  } catch (e) {
    if (gen !== generation) return;
    if (modal.open) modal.close();
    view = null;
    if (e.status === 423)
      authPage(
        "受保护的账本",
        form("unlock", pass("password", "主页访问密码"), "查看账本"),
      );
    else
      authPage(
        e.status === 403 ? "这是一个私密主页" : "无法查看账本",
        `<p>${esc(e.message)}</p>${link("/login", "登录平台", "primary")}`,
      );
  }
}
const menu = [
  ["", "grid", "数据概览"],
  ["game", "game", "游戏账号"],
  ["goals", "goal", "目标管理"],
  ["matches", "rows", "对局管理"],
  ["homepage", "globe", "主页设置"],
  ["security", "lock", "账号安全"],
];
const section = path.split("/")[2] || "";
// Administrative navigation
function operator(name, info) {
  return `<div class="operator"><span class="avatar">${esc(name.slice(0, 1).toUpperCase())}</span><div><strong>${esc(name)}</strong><small>${esc(info)}</small></div></div>`;
}
function workspace(content, platform = false) {
  const items = platform ? platformMenu : menu;
  const base = platform ? "/admin" : "/dashboard";
  const labels = platform
    ? { 0: "平台", 2: "运营", 6: "系统" }
    : { 0: "我的账本", 4: "偏好设置" };
  const pageName = items.find(([k]) => k === section)?.[2] || "后台";
  document.title = pageName + " · HAFU";
  const tools = platform
    ? link("/dashboard", icon("user") + "个人后台", "tiny")
    : (me.admin
        ? link("/admin", icon("shield") + "平台管理", "ghost tiny")
        : "") + link("/u/" + liveName, icon("external") + "查看主页", "tiny");
  root.innerHTML = `<div class="workspace ${platform ? "platform" : "personal"}">
    <aside class="sidebar" aria-label="${platform ? "平台" : "个人"}导航">
      ${brand}
      <nav>${items
        .map(
          ([key, i, label], idx) =>
            (labels[idx]
              ? `<small class="groupLabel">${labels[idx]}</small>`
              : "") +
            `<a ${section === key ? 'class="on" aria-current="page"' : ""} href="${base}${key ? "/" + key : ""}">${icon(i)}${label}${!platform && key === "game" && (me.verify || me.stats.expired) ? '<i class="dot down" title="授权需处理"></i>' : ""}</a>`,
        )
        .join("")}</nav>
      <a class="accountFoot" href="${platform ? "/admin/settings" : "/dashboard/security"}" aria-label="${platform ? "平台设置" : "账号安全"}">${operator(liveName, "UID " + me.uid)}${icon("gear")}</a>
    </aside>
    <div class="desk"><header class="bar"><div class="crumb">${icon(platform ? "shield" : "grid")}${platform ? "平台管理" : "个人后台"}${icon("next")}<strong>${pageName}</strong></div>${brand}<div class="actions">${tools}${ico("exit", "logout", "退出登录")}</div></header>
    <main class="stack" data-section="${esc(section || "overview")}">${content}</main></div>
  </div>`;
  const active = $(".sidebar .on");
  if (active && innerWidth <= 900)
    active.parentNode.scrollLeft = Math.max(
      0,
      active.offsetLeft - innerWidth / 2 + active.offsetWidth / 2,
    );
}
function shell(content) {
  workspace(content);
}

let period = 7;
function trends() {
  const series = new Map(
    (view.trend || []).map(([day, sum, n, wins]) => [day, { sum, n, wins }]),
  );
  const points = Array.from({ length: period }, (_, i) => {
    const key = bj((view.day ?? today()) - (period - i - 1) * 86400).slice(
      0,
      10,
    );
    return {
      label: key.slice(5).replace("-", "/"),
      sum: 0,
      n: 0,
      wins: 0,
      ...series.get(key),
    };
  });
  const total = (key) => points.reduce((t, p) => t + p[key], 0);
  const n = total("n"),
    max = Math.max(0, ...points.map((p) => p.sum)),
    min = Math.min(0, ...points.map((p) => p.sum)),
    range = max - min || 1;
  const zero = max === min ? 50 : (100 * max) / range;
  const chart = points
    .map(({ label, n, sum }, i) => {
      const height = (Math.abs(sum) * 100) / range,
        top = sum < 0 ? zero : zero - height;
      const tip =
        label +
        " · " +
        (n ? n + " 局 · " + amount(sum, true, true) : "无常规对局");
      return `<div class="column ${sum < 0 ? "negative" : ""}" tabindex="0" aria-label="${tip}" style="--bar:${sum ? Math.max(height, 1) : 0}%;--top:${Math.min(99, top)}%;--end:${sum < 0 ? Math.min(100, top + height) : top}%;--shift:${Math.round((0.5 - (i + 0.5) / period) * 100)}cqi"><i></i>${period === 7 && n ? `<em>${amount(sum, true)}</em>` : ""}<span>${i === 0 || i === period - 1 || period === 7 || (i % Math.ceil(period / 5) === 0 && i < period - 2) ? label : ""}</span><b>${tip}</b></div>`;
    })
    .join("");
  return `<section class="card trend"><div class="spread"><h2>每日净收益</h2><div class="segments">${[7, 14, 30].map((x) => `<button data-act="period:${x}" aria-pressed="${period === x}">${x} 天</button>`).join("")}</div></div>
    ${
      n
        ? `<div class="trendTotal"><b>${money(total("sum"))}</b><small>${n} 局 · 撤离率 ${((total("wins") / n) * 100).toFixed(1)}%</small></div>
    <div class="plot" data-days="${period}" style="--zero:${zero}%">${chart}</div>`
        : `<div class="nodata">${icon("chart")}<strong>近 ${period} 天暂无常规对局</strong><small>同步战绩后，这里会显示每天的净收益。</small></div>`
    }
    <small class="footnote">北京时间 · 常规结算模式，不含巅峰赛</small></section>`;
}
function overview() {
  const status = connection(me),
    s = me.stats,
    g = view.goal,
    p = g && progress(g);
  const focus = me.online && !s.expired && !me.verify;
  return (
    head("数据概览", accountAction(me)) +
    metrics(view) +
    `<div class="overviewGrid">${trends()}<section class="card profileSummary"><div class="spread"><h2>游戏账号</h2>${flag(...status)}</div>
    <div class="profileTitle">${icon("game")}<strong>${esc(me.identity?.name || "未绑定角色")}</strong></div>
    ${dl([
      ["同步结果", s.reason || "暂无记录"],
      ["最近同步", time(me.lastSuccess)],
      ["统计开始", time(me.first)],
      ["战绩总数", view.count + " 局"],
      ["主页权限", privacy[me.settings.visibility]],
    ])}
    ${link("/dashboard/game", focus ? "管理游戏授权 " + icon("arrow") : "查看授权设置 " + icon("arrow"), "ghost tiny")}</section></div>
    <div class="overviewGrid"><section class="card"><div class="spread"><h2>最近对局</h2>${link("/dashboard/matches", "全部对局 " + icon("arrow"), "ghost tiny")}</div>
    ${
      view.matches
        .slice(0, 4)
        .map(
          (m) =>
            `<div class="recent"><div class="map-name">${thumbs.has(m.thumb) ? `<img src="${thumbs.get(m.thumb)}" width="52" height="34" alt="">` : ""}<span>${esc(m.map)}<small>${time(m.started ?? m.at).slice(5, 16)}</small></span></div><span class="${m.escaped ? "up" : "down"}">${m.escaped ? "撤离成功" : "撤离失败"}</span><b>${money(m.net)}</b></div>`,
        )
        .join("") || blank("暂无战绩")
    }</section>
    <section class="card goalSummary"><div class="spread"><h2>当前目标</h2>${link("/dashboard/goals", "目标管理 " + icon("arrow"), "ghost tiny")}</div>${g ? `<h3>${esc(g.title)}</h3><small>${types[g.kind]} · ${g.state}</small><div class="big">${p.value}</div><div class="spread"><small>${p.title}</small><strong class="up">${p.pct}</strong></div>${p.bar}<small>${p.hint}</small>` : blank("暂未设置目标") + btn(icon("plus") + "新建目标", "new", "tiny")}</section></div>`
  );
}
function goalCard(g) {
  if (!g)
    return card(
      "尚未设置目标",
      `<p>你可以只记录战绩，也可以选择净收益、总资产或哈夫币余额目标。</p>${btn("创建第一个目标", "new", "primary")}`,
    );
  const p = progress(g);
  const elapsed = Math.max(
    1,
    Math.floor((Math.min(now(), g.end || now()) - g.start) / 86400) + 1,
  );
  const average = g.done / elapsed;
  const rest = g.target - g.done;
  const forecast =
    g.kind === "net" &&
    g.start <= now() &&
    rest > 0 &&
    (!g.end || g.end > now())
      ? dl([
          ["日均净收益", amount(Math.round(average), true)],
          [
            "按当前速度预计",
            average > 0 && Math.ceil(rest / average) < 36500
              ? time(now() + Math.ceil(rest / average) * 86400).slice(0, 10)
              : "暂无估算",
          ],
          ...(g.end
            ? [
                [
                  "时间进度",
                  (((now() - g.start) * 100) / (g.end - g.start)).toFixed(1) +
                    "%",
                ],
              ]
            : []),
        ])
      : "";
  return card(
    "",
    `<div class="spread"><h2>${icon("goal")}${esc(g.title)}</h2><span class="tag">${g.state}</span></div><div class="three">${[
      ["目标金额", amount(g.target)],
      ["已完成", money(g.done)],
      [p.title, p.value],
    ]
      .map(
        ([a, b]) => `<div><small>${a}</small><div class="big">${b}</div></div>`,
      )
      .join(
        "",
      )}</div>${p.bar}<div class="spread"><small>${types[g.kind]} · ${p.hint}</small><strong class="up">${p.pct}</strong></div>
 <div class="goalFacts">${dl([["开始时间", time(g.start)], ["截止时间", g.end ? time(g.end) : "长期有效"], ...(g.count != null ? [["计入对局", g.count + " 局"]] : []), ...(g.kind !== "net" ? [["目标资产采样", time(g.sampleAt)]] : [])])}
 ${forecast}</div><div class="actions line">${btn("目标明细", "detail", "primary") + btn("编辑", "edit") + btn("增加目标", "increase") + btn("减少目标", "decrease") + btn("归档", "archive") + btn("取消目标", "cancelGoal", "ghost")}</div>`,
  );
}
function showGoalForm(edit) {
  const rate = me.settings.rate;
  pop(
    edit ? (edit === "increase" ? "增加目标" : "减少目标") : "新建目标",
    form(
      "goalForm",
      `${edit ? "" : input("title", "目标名称", "", "text", 'required maxlength="48"') + select("kind", "统计方式", types, "net") + input("start", "开始时间 · 北京时间", dt(Math.max(today(), me.first)), "datetime-local") + input("end", "截止时间 · 留空长期有效", "", "datetime-local", "")}
 ${input("at", "记录时间 · 北京时间", dt(now()), "datetime-local")}<div class="two">${select("currency", "金额单位", { hafu: "哈夫币", rmb: "人民币" }) + input("amount", "金额", "", "text", 'required inputmode="decimal"')}</div><small id="convert">1 元 = ${rate.toLocaleString()} 哈夫币</small>${input("note", "备注", "", "text", 'maxlength="100"')}`,
      "确认保存",
    ),
  );
  authState.edit = edit;
}
function renewalLogs(r, admin = false) {
  return (
    r.logs
      .map(([at, id, kind, ok, msg]) =>
        pair(
          '<b class="' +
            (ok ? "up" : "down") +
            '">' +
            esc(kind) +
            "</b>" +
            (admin ? " · UID " + id : "") +
            "<small>" +
            time(at) +
            "</small>",
          esc(msg),
        ),
      )
      .join("") || blank("暂无授权维护记录")
  );
}
function renewalAdmin(a) {
  const r = a.renewal,
    [total, ok] = r.counts,
    users = new Map(a.users.map((x) => [x.uid, x]));
  const metrics = [
    ["计划中", r.queue.filter((x) => x.due != null).length],
    ["等待验证", a.users.filter((x) => x.verify).length],
    ["需重新扫码", r.queue.filter((x) => x.halted).length],
    ["今日维护成功", ok + " / " + total],
  ];
  return (
    '<div class="four">' +
    metrics
      .map(([k, n]) =>
        card(
          "",
          "<small>" + k + '</small><strong class="big">' + n + "</strong>",
        ),
      )
      .join("") +
    "</div>" +
    card(
      "授权计划",
      "<small>全天运行 · 每 " +
        r.interval +
        " 分钟 · 北京时间</small>" +
        (r.queue
          .map((x) => {
            const u = users.get(x.uid);
            if (!u) return "";
            return pair(
              esc(u.name) +
                " · " +
                u.uid +
                "<small>" +
                syncState(u) +
                " · 连续失败 " +
                x.failures +
                " 次</small>",
              "<small>" +
                renewalTime(x) +
                "</small>" +
                btn("详情", "member:" + x.uid, "tiny"),
            );
          })
          .join("") || blank("暂无连接账号")),
    ) +
    card(
      "最近维护记录",
      `<div class="memberTools"><input type="search" aria-label="查找维护记录" placeholder="查找 UID、时间或错误码" data-search="maintenance"><select id="logState" aria-label="维护结果"><option value="">全部结果</option><option value="up">维护成功</option><option value="down">维护失败</option></select></div><div id="maintenance">${renewalLogs(r, true)}</div><small id="maintenanceEmpty" hidden>未找到符合条件的维护记录</small>`,
      "maintenanceLog",
    )
  );
}
function platformOverview(a) {
  const u = a.users,
    c = a.config,
    issues = u.filter(issue),
    active = u.filter(
      (x) => x.online && !x.disabled && !x.closing && !issue(x),
    ).length;
  const row = (x, problem = false) =>
    `<div class="userRow">${operator(x.name, "UID " + x.uid)}${flag(problem ? syncState(x) : accountState(x), problem ? "bad" : x.disabled ? "idle" : "ok")}${btn("详情", "member:" + x.uid, "tiny")}</div>`;
  const stats = [
    ["all", "user", "violet"],
    ["bound", "game", "sky"],
    ["online", "shield", "jade"],
    ["issue", "alert", "amber"],
  ];
  return `<div class="four">${stats.map(([key, i, color]) => `<a class="card stat ${color}" href="/admin/users?filter=${key}"><span class="symbol">${icon(i)}</span><div><small>${filters[key]}</small><strong class="big">${u.filter((x) => fits(x, key)).length}</strong></div>${icon("arrow")}</a>`).join("")}</div>
  <div class="overviewGrid">
    <section class="card"><div class="spread"><h2>待处理账号 <em>${issues.length}</em></h2>${link("/admin/sync?filter=issue", "查看详情 " + icon("arrow"), "ghost tiny")}</div>
    ${
      issues
        .slice(0, 4)
        .map((x) => row(x, true))
        .join("") ||
      `<div class="nodata">${icon("shield")}<strong>没有待处理的同步异常</strong><small>授权过期、等待验证和同步失败的账号会出现在这里。</small></div>`
    }</section>
    <section class="card service"><div class="spread"><h2>平台运行</h2>${link("/admin/settings", "设置 " + icon("gear"), "tiny ghost")}</div>
      ${pair("新用户注册", flag(c.signup ? "已开放" : "已关闭", c.signup ? "ok" : "idle"))}
      ${pair("自动同步", "访问时检查 · 超过 30 分钟")}${pair("授权检查", "每 " + a.renewal.interval + " 分钟")}${pair("正常授权", active + " 个账号")}
    </section>
    <section class="card"><div class="spread"><h2>近期注册</h2>${link("/admin/users", "全部用户 " + icon("arrow"), "ghost tiny")}</div>${u
      .slice(0, 5)
      .map((x) => row(x))
      .join("")}</section>
    <section class="card"><div class="spread"><h2>最近操作</h2>${link("/admin/audit", "全部日志 " + icon("arrow"), "ghost tiny")}</div>${events(a.events.slice(0, 4))}</section>
  </div>`;
}
function settingsPage() {
  const s = me.settings;
  return (
    head("主页设置") +
    card(
      "专属地址",
      `<div>${me.names.map((n) => pair(`/u/${esc(n)}`, ico("copy", "copy:" + n, "复制主页地址"))).join("")}</div><small>主名即用户名，不可更改。两个别名可选，修改或移除已有别名需间隔 30 天。</small>`,
    ) +
    card(
      "",
      form(
        "settings",
        input("title", "主页标题", s.title, "text", 'maxlength="48" required') +
          `<div class="two">${[1, 2].map((i) => input("alias" + i, "别名 " + i, me.names[i] || "", "text", 'maxlength="24"') + `<small id="alias${i}"></small>`).join("")}</div>` +
          select(
            "visibility",
            "访问权限",
            { private: "仅自己可见", password: "需要密码", public: "公开访问" },
            s.visibility,
          ) +
          input(
            "viewPass",
            me.hasPass ? "主页密码 · 留空不变" : "独立主页密码 · 最少 6 位",
            "",
            "password",
            'autocomplete="new-password" minlength="6"',
          ) +
          select("third", "未设置目标时展示", thirds, s.third) +
          `<h3 class="line">访客可见内容</h3><div class="grid">${Object.entries(
            {
              assets: "账号总资产",
              balance: "哈夫币余额",
              today: "今日净收益",
              yesterday: "昨日净收益",
              goal: "目标与进度卡",
              changes: "目标调整记录",
              notes: "调整备注",
              yuan: "人民币金额",
              games: "对局明细",
              nickname: "游戏角色昵称",
              uid: "用户 UID",
              sync: "允许访客同步（含打开主页时自动同步）",
              verify: "允许访客完成验证",
            },
          )
            .map(([k, l]) => check(k, l, s[k]))
            .join(
              "",
            )}</div><small>可见战绩包含逐局金额。关闭某一汇总指标不会隐藏原始战绩。隐藏对应资产后，相关资产目标也会隐藏。</small>`,
      ),
    )
  );
}
function securityPage(a) {
  return (
    head("账号安全") +
    card(
      "登录设备",
      `<div>${a.sessions.map(([id, device, created, expires, self]) => pair(`${self ? "当前设备 · " : ""}${time(created)}<small>${esc(device)}<br>到期 ${time(expires)}</small>`, self ? '<span class="tag">当前</span>' : btn("撤销", "revoke:" + id, "tiny"))).join("")}</div><div class="actions">${btn("退出其他所有设备", "revoke:0") + btn("修改登录密码", "password") + btn("修改密保问题", "questions")}</div>`,
    ) +
    card("最近安全与账本记录", events(a.events)) +
    card(
      "账号注销",
      `<p>申请后主页和同步立即暂停，游戏授权清除。7 天内可撤销，期满清除主库中的账号、战绩和目标，并释放名称和 QQ 绑定。离线备份需单独清理。</p>${me.admin ? "请先在平台管理中移交权限。" : btn("申请注销", "closing", "danger")}`,
    )
  );
}
function eventLabel(label) {
  const ops = {
    goal: "创建目标",
    adjust: "调整目标",
    edit: "编辑目标",
    include: "调整对局计入状态",
    range: "修改统计范围",
    rules: "修改计入规则",
    archive: "归档目标",
    dismiss: "关闭目标提醒",
    map: "编辑地图",
    config: "修改平台设置",
    reserve: "保留名称",
    release: "释放名称",
    transfer: "移交权限",
  };
  return label.replace(
    /^(账本 · |平台操作 )([a-z]+)/,
    (_, prefix, op) => prefix + (ops[op] ?? op),
  );
}
const events = (data) =>
  `<div>${data.map(([at, id, label]) => pair(`${esc(eventLabel(label))}<small>UID ${id}</small>`, `<small>${time(at)}</small>`)).join("")}</div>`;

const platformMenu = [
  ["", "grid", "平台概览"],
  ["users", "user", "用户管理"],
  ["sync", "sync", "同步状态"],
  ["renewal", "shield", "授权维护"],
  ["names", "tag", "名称管理"],
  ["maps", "globe", "地图规则"],
  ["audit", "rows", "操作日志"],
  ["settings", "gear", "平台设置"],
];
const isPlatform = path === "/admin" || path.startsWith("/admin/");
const privacy = { private: "私密", public: "公开", password: "密码访问" };
const accountState = (x) =>
  x.closing ? "注销中" : x.disabled ? "已禁用" : x.admin ? "管理员" : "正常";
const issue = (x) => !!(x.verify || x.stats.expired || x.stats.ok === false);
const syncState = (x) =>
  x.disabled || x.closing
    ? "已暂停"
    : !x.bound
      ? "未绑定"
      : !x.online
        ? "未授权"
        : x.verify
          ? "待验证"
          : x.stats.expired
            ? "授权失效"
            : issue(x)
              ? "同步失败"
              : "已授权";
const filters = {
  all: "全部用户",
  bound: "已绑定 QQ",
  unbound: "未绑定 QQ",
  online: "保留授权",
  issue: "同步异常",
  disabled: "已禁用",
  closing: "注销中",
  admin: "管理员",
};
let group = new URLSearchParams(location.search).get("filter") || "all",
  query = "",
  memberPage = 1;
function fits(x, k) {
  return (
    {
      bound: x.bound,
      unbound: !x.bound,
      issue: issue(x),
      online: x.online,
      disabled: x.disabled,
      closing: !!x.closing,
      admin: x.admin,
    }[k] ?? true
  );
}
function memberList() {
  const queue = section === "sync";
  const rows = adminData.users.filter(
    (x) =>
      (!queue || x.bound) &&
      fits(x, group) &&
      [x.uid, x.name, x.aliases || ""].some((n) =>
        String(n).toLowerCase().includes(query.trim().toLowerCase()),
      ),
  );
  if (queue)
    rows.sort(
      (a, b) =>
        Number(issue(b)) - Number(issue(a)) || a.lastSuccess - b.lastSuccess,
    );
  const pages = Math.max(1, Math.ceil(rows.length / 10));
  memberPage = Math.max(1, Math.min(memberPage, pages));
  return (
    `<div class="memberLine captions"><span>用户 / UID</span><span>${queue ? "最近同步" : "账号状态"}</span><span>WeGame</span><span>${queue ? "最近成功时间" : "注册时间"}</span><span></span></div>` +
    (rows
      .slice((memberPage - 1) * 10, memberPage * 10)
      .map(
        (x) =>
          `<div class="memberLine">${operator(x.name, "#" + x.uid + " " + (x.aliases || ""))}<span class="${x.disabled ? "warn" : ""}">${queue ? esc(x.stats.reason || "暂无记录") : accountState(x)}</span>${flag(syncState(x), issue(x) ? "bad" : syncState(x) === "已授权" ? "ok" : "idle")}<small>${queue ? time(x.lastSuccess) : time(x.created)}</small>${btn("详情", "member:" + x.uid, "tiny")}</div>`,
      )
      .join("") || blank("没有符合条件的用户")) +
    `<div class="spread memberFoot"><small>共 ${rows.length} 人</small><div class="actions">${ico("prev", "membersPrev", "上一页")}${memberPage} / ${pages}${ico("next", "membersNext", "下一页")}</div></div>`
  );
}
function memberDetail(x) {
  pop(
    x.name + " · UID " + x.uid,
    dl([
      ["账号状态", accountState(x)],
      ["注册时间", time(x.created)],
      ["别名", x.aliases || "—"],
      ["主页权限", privacy[x.visibility]],
      ["有效登录会话", x.sessions],
      ["已保存对局", x.matches],
      ["上次成功换票", time(x.stats.refreshed)],
      ["最近授权检查", x.stats.check],
      ["网页检查", x.stats.web?.check?.result || "未检查"],
      ["业务票响应", x.stats.web?.check?.change || "未确认"],
      ["WeGame", syncState(x)],
      ["同步结果", x.stats.reason || "暂无记录"],
      ["最近成功时间", time(x.lastSuccess)],
      ["注销时间", x.closing ? time(x.closing) : "—"],
    ]) +
      (x.admin || x.closing
        ? blank("管理员和注销中的账号仅支持查看")
        : `<div class="actions">${x.sessions ? btn("强制下线", "signout:" + x.uid) : ""}${x.visibility !== "private" ? btn("主页设为私密", "private:" + x.uid) : ""}${btn(x.disabled ? "恢复账号" : "禁用账号", (x.disabled ? "enable:" : "disable:") + x.uid, x.disabled ? "primary" : "danger")}</div>` +
          (!x.disabled
            ? btn("移交管理权限", "transfer:" + x.uid, "ghost")
            : "")),
  );
}
function mapLibrary(maps) {
  return card(
    "",
    `<div class="spread"><small>纵横巅峰赛始终强制排除，未识别的地图默认排除。</small>${btn(icon("plus") + "添加地图", "map:new", "tiny primary")}</div>
  <input type="search" data-search="mapTiles" aria-label="查找地图" placeholder="按地图名称、模式或编号查找">
  <div class="mapTiles" id="mapTiles">${maps
    .map(
      ([code, label, special, thumb]) =>
        `<div class="mapTile">${thumbs.has(thumb) ? `<img src="${thumbs.get(thumb)}" alt="">` : icon("globe")}
     <div><strong>${esc(label)}</strong><small>${esc(code)}${special ? ' · <span class="lav">强制排除</span>' : ""}</small></div>${btn("编辑", "map:" + code, "tiny")}</div>`,
    )
    .join(
      "",
    )}</div><small hidden id="mapTilesEmpty">未找到符合条件的地图</small>`,
  );
}
function platform(a) {
  const title = platformMenu.find(([k]) => k === section)?.[2];
  let body = "";
  if (!section) {
    body = platformOverview(a);
  } else if (["users", "sync"].includes(section)) {
    body = card(
      "",
      `<div class="quickFilters">${(section === "sync" ? ["all", "issue", "online"] : ["all", "bound", "issue", "disabled"]).map((k) => `<button data-act="filterGroup:${k}" aria-pressed="${k === group}">${section === "sync" && k === "all" ? "全部已绑定" : filters[k]}<b>${a.users.filter((x) => (section !== "sync" || x.bound) && fits(x, k)).length}</b></button>`).join("")}</div><div class="memberTools"><input aria-label="搜索用户" id="search" type="search" placeholder="搜索 UID、用户名或别名" value="${esc(query)}"><select aria-label="状态筛选" id="memberFilter">${Object.entries(
        filters,
      )
        .filter(
          ([k]) => section !== "sync" || !["bound", "unbound"].includes(k),
        )
        .map(
          ([k, l]) =>
            `<option value="${k}" ${k === group ? "selected" : ""}>${k === "all" && section === "sync" ? "全部已绑定" : l}</option>`,
        )
        .join("")}</select></div><div id="members">${memberList()}</div>`,
    );
  } else if (section === "renewal") body = renewalAdmin(a);
  else if (section === "settings") body = adminSettings(a);
  else if (section === "maps") body = mapLibrary(a.maps);
  else if (section === "names")
    body = card(
      "保留名称",
      form("reserve", input("reserve", "名称"), "添加保留名称") +
        `<div class="inline">${a.reserved.map((n) => (["admin", "administrator", "system", "root", "support", "official", "demo", "hafu"].includes(n) ? `<span class="tag">${esc(n)}</span>` : btn(esc(n) + " ×", "release:" + n, "tiny"))).join("")}</div>`,
    );
  else if (section === "audit") body = card("最近操作", events(a.events));
  else body = blank("页面不存在");
  workspace(
    head(
      title || "平台管理",
      section === "settings"
        ? btn("备份数据库", "backup")
        : btn(icon("sync") + " 刷新", "platformRefresh", "tiny"),
    ) + body,
    true,
  );
  if (section === "settings") updateSettings($("#config"));
}
async function dashboard() {
  try {
    me = await api("me");
  } catch (e) {
    if (e.status === 401) {
      location.replace("/login");
      return;
    }
    throw e;
  }
  if (me.closing) {
    authPage(
      "注销冷静期",
      `<p>${time(me.closing)} 后将永久清理账号。撤销后请使用原 QQ 重新授权。</p>${btn("撤销注销", "restore", "primary") + btn("退出", "logout")}`,
    );
    return;
  }
  liveName = me.names[0];
  if (isPlatform) {
    if (!me.admin) {
      shell(blank("无权访问平台管理"));
      return;
    }
    adminData = await api("admin");
    platform(adminData);
    return;
  }
  view = await api("view", {
    name: liveName,
    manage: true,
    entry: sync.entry,
    trend: !section,
    page,
    size,
    filter,
    date: dateFilter,
  });
  page = view.page || 1;
  let html = "";
  if (section === "game") html = gamePage(me, view);
  else if (section === "homepage") html = settingsPage();
  else if (section === "security") html = securityPage(await api("security"));
  else if (section === "goals") {
    history = await api("history");
    html =
      head(
        "目标管理",
        view.goal ? "" : btn(icon("plus") + "新建目标", "new", "primary"),
      ) +
      goalCard(view.goal) +
      card(
        "历史目标",
        history.length
          ? `<div>${history.map((g, i) => pair(`${esc(g.title)}<small>${time(g.closed)} · ${g.cancel ? "已取消" : g.state} · ${amount(g.done)} / ${amount(g.target)}</small>`, btn("查看", "history:" + i, "tiny"))).join("")}</div>`
          : blank("归档后会保留当时的结算快照"),
      );
  } else if (section === "matches") {
    html =
      head("对局管理", me.online ? btn(icon("sync") + "同步", "sync") : "") +
      card(
        "",
        `<form id="filter" class="pair"><div class="two">${input("filter", "地图关键词", filter, "text", "") + input("date", "北京时间", dateFilter, "date", "")}</div><button>筛选</button></form><div class="scroll">${table(view, true)}</div>${pager(view, page, size)}`,
      ) +
      card(
        "默认计入规则",
        form(
          "rules",
          `<div class="grid">${me.maps.map(([code, l, off]) => check("map" + code, code + " · " + l + (off ? " · 排除" : ""), !off && me.settings.maps.includes(code), off)).join("")}</div>${input("rate", "兑换比例 · 每元哈夫币", me.settings.rate, "number")}<small>规则会重新计算未归档目标，保留手动选择。历史金额使用当时的兑换比例。</small>`,
        ),
      );
  } else if (section === "") {
    html = overview();
  } else html = blank("页面不存在");
  shell(
    (me.verify && section && section !== "game"
      ? btn("完成 WeGame 安全验证", "verify", "primary")
      : "") + html,
  );
  sync.render(view);
  const g = view.goal;
  if (
    g?.state === "已达成" &&
    !g.notice &&
    !modal.open &&
    ["", "goals"].includes(section)
  )
    pop(
      "目标已达成",
      `<div class="big up">${progress(g).value}</div><p>${esc(g.title)} 已完成 ${progress(g).pct}。继续统计时，后续亏损可能令进度回落。</p><div class="actions">${btn("继续统计", "dismiss") + btn("归档目标", "archive", "primary")}</div>`,
    );
}
async function qr(recovery = false, data = {}) {
  pop(recovery ? "已绑定 QQ 找回" : "连接 WeGame", "<p>正在请求二维码…</p>");
  const r = await api("qr", { ...data, recovery });
  if (!modal.open) {
    await api("cancel", { sessionId: r.sessionId });
    return;
  }
  const key = r.sessionId;
  qrKey = key;
  pop(
    "手机 QQ 扫码",
    `<img class="qr" src="${esc(r.image)}" alt="登录二维码"><p>请用${recovery ? "已绑定的" : ""}手机 QQ 扫码并确认。不要分享此二维码。</p>`,
  );
  const poll = async () => {
    if (!modal.open || qrKey !== key) return;
    try {
      const x = await api("poll", { sessionId: key });
      if (qrKey !== key || !modal.open) return;
      if (x.waiting) {
        polling = setTimeout(poll, 2300);
        return;
      }
      if (recovery) {
        qrKey = "";
        modal.close();
        resetPage(x);
        return;
      }
      pop(
        "确认游戏身份",
        `<h3>${esc(x.identity.name)} · ${esc(x.identity.masked)}</h3><p>绑定后不可更换 QQ。请核对角色后再导入。授权有效期由 WeGame 决定。</p>` +
          form(
            "confirm",
            me.identity
              ? "<p>恢复原角色授权，保留原有对局和目标。</p>"
              : select("period", "从什么时候开始记录？", {
                  0: "今天",
                  6: "最近 7 天",
                  29: "最近 30 天",
                  month: "本月第一天",
                  custom: "自定义时间",
                }) +
                  input("first", "北京时间", dt(me.first), "datetime-local") +
                  "<small>实际可获取的历史范围取决于 WeGame。</small>",
            "确认绑定并同步",
          ),
      );
    } catch (e) {
      error(e);
    }
  };
  polling = setTimeout(poll, 2200);
}
function resetPage(x) {
  authState.ticket = x.ticket;
  authPage(
    "设置新密码",
    form(
      "recover",
      (authState.method === "qq"
        ? ""
        : pass("a1", esc(x.q1)) + pass("a2", esc(x.q2))) + newPass(),
      "验证并重置密码",
    ) + link("/forgot", "重新验证", "ghost"),
  );
}
const sync = createSync({
  name: () => liveName,
  refresh: async () => {
    if (path.startsWith("/u/")) return publicPage();
    if (
      !["", "matches", "game", "goals"].includes(section) ||
      modal.open ||
      $("#range[data-dirty]") ||
      document.activeElement.matches("input,textarea,select")
    )
      return;
    await dashboard();
  },
  challenge: async () => {
    if (document.visibilityState === "visible") {
      shown = true;
      await verify().catch(error);
    }
  },
});
async function verify() {
  if (!window.TencentCaptcha)
    await new Promise((resolve, reject) => {
      let s = document.createElement("script");
      s.src = "https://ssl.captcha.qq.com/TCaptcha.js";
      s.onload = resolve;
      s.onerror = () => reject(Error("验证组件加载失败"));
      document.head.append(s);
    });
  new window.TencentCaptcha("2060857906", async (r) => {
    if (r.ret !== 0) return;
    await sync.run(false, { ticket: r.ticket, randstr: r.randstr });
  }).show();
}
async function reload() {
  if (path.startsWith("/u/")) return publicPage();
  return dashboard();
}
function error(e) {
  const target = modal.open ? $("#modalError") : null;
  if (target) target.textContent = e.message;
  else toast(e.message);
}
async function action(act) {
  const [a, arg] = act.split(":");
  if (a === "cadence") {
    const f = $("#config");
    f.elements.interval.value = arg;
    updateSettings(f);
    return;
  }
  if (a === "gameTab") {
    selectGameTab(me, arg);
    return;
  }
  if (a === "filterGroup") {
    const select = $("#memberFilter");
    select.value = arg;
    select.dispatchEvent(new Event("input", { bubbles: true }));
    return;
  }
  if (a === "period") {
    period = Number(arg);
    $(".trend").outerHTML = trends();
    document
      .querySelector('.segments [aria-pressed="true"]')
      .focus({ preventScroll: true });
    return;
  }
  if (a === "auth-check" || a === "auth-refresh") {
    const result = await api(a);
    await dashboard();
    toast(result.reason);
    return;
  }
  if (a === "close") {
    modal.close();
    return;
  }
  if (a === "logout") {
    await api("logout");
    localStorage.setItem("hafu.logout", String(Date.now()));
    location.replace("/login");
    return;
  }
  if (a === "captcha") {
    challenge = await api("challenge");
    $('[data-act="captcha"] img').src = challenge.image;
    return;
  }
  if (a === "copy") {
    await navigator.clipboard.writeText(location.origin + "/u/" + arg);
    toast("主页链接已复制");
    return;
  }
  if (a === "prev" || a === "next") {
    page += a === "prev" ? -1 : 1;
    await reload();
    return;
  }
  if (a === "flip") {
    flipIncomeDay(view);
    $(".metrics").outerHTML = metrics(view);
    return;
  }
  if (a === "detail" || a === "history") {
    pop("目标明细", goalDetails(a === "detail" ? view.goal : history[+arg]));
    return;
  }
  if (["increase", "decrease", "new"].includes(a)) {
    showGoalForm(a === "new" ? "" : a);
    return;
  }
  if (a === "edit") {
    const g = view.goal;
    pop(
      "编辑目标",
      form(
        "edit",
        input("title", "目标名称", g.title) +
          input("start", "开始时间 · 北京时间", dt(g.start), "datetime-local") +
          input(
            "end",
            "截止时间 · 留空长期有效",
            dt(g.end),
            "datetime-local",
            "",
          ) +
          input("note", "备注", g.note, "text", 'maxlength="100"'),
      ),
    );
    return;
  }
  if (a === "qr") {
    await qr();
    return;
  }
  if (a === "verify") {
    await verify();
    return;
  }
  if (a === "archive" || a === "cancelGoal") {
    if (
      !confirm(
        a === "archive"
          ? "归档后将冻结目标结算，确定继续？"
          : "取消后将保留历史快照，确定继续？",
      )
    )
      return;
    await api("archive", { id: view.goal.id, cancel: a === "cancelGoal" });
  } else if (a === "dismiss") {
    await api("dismiss", { id: view.goal.id });
  } else if (a === "password" || a === "questions") {
    pop(
      a === "password" ? "修改密码" : "修改密保",
      form(
        a === "password" ? "password" : "questions-edit",
        pass() + (a === "password" ? newPass() : qs()),
      ),
    );
    return;
  } else if (a === "closing") {
    pop(
      "申请注销",
      form(
        "close",
        pass() +
          `<p>7 天后永久删除，立即停止游戏授权。</p><label class="check"><input type="checkbox" required>我了解并确认注销后果</label>`,
        "确认申请",
      ),
    );
    return;
  } else if (a === "revoke") await api("revoke", { id: +arg });
  else if (a === "disconnect") {
    if (!confirm("退出游戏授权后保留 QQ 绑定、战绩和目标。确定继续？")) return;
    await api("disconnect");
  } else if (a === "restore") await api("restore");
  else if (a === "backup") {
    const x = await api("backup");
    pop(
      "已完成服务器备份",
      `<p>已保存在服务数据目录中。备份包含敏感数据，请勿公开。</p><strong>${esc(x.file)}</strong>`,
    );
    return;
  } else if (a === "map") {
    const [c, l, t, thumb] = adminData.maps.find((m) => m[0] === arg) || [];
    pop(
      "地图配置",
      form(
        "map",
        input("code", "地图编号", c, "text", c ? "readonly" : "required") +
          input("label", "地图名称与模式", l) +
          select(
            "thumb",
            "缩略图",
            {
              "": "不显示",
              ...Object.fromEntries([...thumbs.keys()].map((k) => [k, k])),
            },
            thumb,
          ) +
          check("special", "模拟结算，强制排除", t, c === "3931"),
      ),
    );
    return;
  } else if (a === "transfer") {
    authState.target = +arg;
    pop(
      "移交平台管理权限",
      form(
        "transfer",
        `<p>转移至 UID ${+arg} 后你将失去管理权限。</p>` + pass(),
        "确认移交",
      ),
    );
    return;
  } else if (a === "platformRefresh") return dashboard();
  else if (a === "member")
    return memberDetail(adminData.users.find((x) => x.uid === +arg));
  else if (["membersPrev", "membersNext"].includes(a)) {
    memberPage += a === "membersNext" ? 1 : -1;
    $("#members").innerHTML = memberList();
    return;
  } else if (["disable", "enable", "private", "signout"].includes(a)) {
    const x = adminData.users.find((x) => x.uid === +arg);
    const msg = {
      disable: "禁用账号并撤销会话，主页和同步将暂停",
      enable: "恢复账号访问权限",
      private: "将主页设为私密，撤销所有访客访问凭证。用户可自行重新开放",
      signout: "退出所有设备上的平台登录，保留游戏授权",
    };
    if (!confirm(x.name + "（UID " + x.uid + "）\n" + msg[a] + "。确认继续？"))
      return;
    await api("manage", { action: a, uid: x.uid });
  } else if (a === "release") {
    if (!confirm("确认执行此操作？")) return;
    await api("manage", { action: a, uid: +arg, reserve: arg });
  } else if (a === "terms" || a === "privacy") {
    pop(
      a === "terms" ? "使用说明" : "隐私说明",
      a === "terms"
        ? "<p>请仅连接本人有权使用的游戏账号。第三方接口、授权时效和历史范围由游戏服务决定，数据仅供核对。</p>"
        : "<p>登录密码和答案以哈希保存。游戏授权凭据与战绩保存在服务器数据库。仅在授权、同步和验证时连接腾讯服务。公开主页会展示你选择的字段。注销冷静期结束后主库数据删除，服务器备份单独保留。</p>",
    );
    return;
  } else return;
  modal.close();
  toast("操作完成");
  await reload();
}
document.addEventListener("click", async (e) => {
  const b = e.target.closest("[data-act]");
  if (!b || b.disabled) return;
  if (b.dataset.act === "sync") return sync.run();
  if (b.dataset.act === "resetConfig") {
    const f = $("#config");
    f.reset();
    updateSettings(f);
    return;
  }
  b.disabled = true;
  b.setAttribute("aria-busy", "true");
  try {
    await action(b.dataset.act);
  } catch (e) {
    error(e);
  } finally {
    b.disabled = false;
    b.removeAttribute("aria-busy");
  }
});
document.addEventListener("keydown", (e) => {
  if (["Enter", " "].includes(e.key) && e.target.matches("[role=button]")) {
    e.preventDefault();
    e.target.click();
  }
});
document.addEventListener("submit", async (e) => {
  e.preventDefault();
  const f = e.target,
    k = f.id,
    b = Object.fromEntries(new FormData(f));
  for (const c of f.querySelectorAll("[type=checkbox]")) b[c.name] = c.checked;
  const button = f.querySelector("button:not([type=button])");
  if (button?.disabled) return;
  if (button) button.disabled = true;
  const msg = f.querySelector(".error");
  if (msg) msg.textContent = "";
  try {
    if (k === "register") {
      await api("available", { name: b.name });
      authState = b;
      authPage(
        "设置密保",
        form(
          "complete",
          "<small>第 2 步 / 共 2 步 · 请牢记答案，未绑定 QQ 时它们是唯一找回方式。</small>" +
            qs(),
          "注册并登录",
        ) + link("/register", "上一步", "ghost"),
      );
      return;
    }
    if (k === "login" || k === "complete") {
      await api(k === "login" ? "login" : "register", { ...authState, ...b });
      location.replace(k === "login" ? "/dashboard" : "/dashboard/game");
      return;
    }
    if (k === "forgot") {
      authState = { name: b.name, method: b.method };
      let data = { ...b, challenge: challenge.challenge };
      if (b.method === "qq") await qr(true, data);
      else resetPage(await api("questions", data));
      return;
    }
    if (k === "recover") {
      await api("recover", { ...authState, ...b });
      location.replace("/login");
      return;
    }
    if (k === "unlock") {
      await api("unlock", { ...b, name: liveName });
      await publicPage();
      return;
    }
    if (k === "filter") {
      filter = b.filter;
      dateFilter = b.date;
      page = 1;
    } else if (k === "confirm") {
      await api("confirm", {
        sessionId: qrKey,
        first: b.first || dt(me.first),
      });
      qrKey = "";
      setTimeout(() => dashboard().catch(error), 6000);
    } else if (k === "edit") {
      await api("edit", { ...b, id: view.goal.id });
    } else if (k === "goalForm") {
      await api(authState.edit ? "adjust" : "goal", {
        ...b,
        id: view.goal?.id,
        minus: authState.edit === "decrease",
      });
    } else if (k === "rules") {
      b.maps = me.maps.map((m) => m[0]).filter((c) => b["map" + c]);
      await api(k, b);
    } else if (["map", "reserve", "config", "transfer"].includes(k)) {
      await api("manage", { ...b, action: k, uid: authState.target });
      if (k === "transfer") {
        location.replace("/dashboard");
        return;
      }
    } else {
      await api(k, b);
      if (k === "password") {
        localStorage.setItem("hafu.logout", String(Date.now()));
        location.replace("/login");
        return;
      }
    }
    if (k !== "filter") toast("已保存");
    modal.close();
    await dashboard();
  } catch (ex) {
    if (msg) msg.textContent = ex.message;
    else error(ex);
    if (k === "forgot") action("captcha").catch(error);
  } finally {
    if (button) button.disabled = false;
  }
});
let typing;
document.addEventListener("input", (e) => {
  const el = e.target;
  if (el.form?.id === "config") {
    updateSettings(el.form);
    return;
  }
  if (el.form?.id === "range") {
    rangeChanged(el, view);
    return;
  }
  if (el.dataset.search || el.id === "logState") {
    const id = el.dataset.search || "maintenance",
      panel = $("#" + id);
    const keyword = $(`[data-search="${id}"]`).value.trim().toLowerCase(),
      state = $("#logState")?.value;
    const entries = panel.querySelectorAll(".mapTile,.entry");
    let found = 0;
    for (const row of entries) {
      row.hidden =
        !row.textContent.toLowerCase().includes(keyword) ||
        Boolean(state && !row.querySelector("b." + state));
      if (!row.hidden) found++;
    }
    $("#" + id + "Empty").hidden = found > 0 || !entries.length;
    return;
  }
  if (el.id === "search") {
    query = el.value;
    memberPage = 1;
    $("#members").innerHTML = memberList();
  } else if (el.id === "memberFilter") {
    group = el.value;
    document
      .querySelectorAll(".quickFilters button")
      .forEach((b) =>
        b.setAttribute(
          "aria-pressed",
          String(b.dataset.act === "filterGroup:" + group),
        ),
      );
    memberPage = 1;
    $("#members").innerHTML = memberList();
  }
  if (
    (el.name === "name" && path === "/register") ||
    ["alias1", "alias2"].includes(el.name)
  ) {
    const box = $(el.name === "name" ? "#available" : "#" + el.name);
    if (!box) return;
    clearTimeout(typing);
    const n = el.value.trim().toLowerCase();
    box.textContent = "";
    if (n)
      typing = setTimeout(async () => {
        try {
          await api("available", { name: n });
          box.textContent = "✓ 可用 · /u/" + n;
        } catch (e) {
          box.textContent = e.message;
        }
      }, 360);
  }
  if (el.form?.id === "goalForm") {
    const f = el.form.elements;
    $("#convert").textContent =
      f.currency.value === "rmb"
        ? "折算 " +
          amount(
            Math.round(Number(f.amount.value || 0) * me.settings.rate),
            false,
            true,
          ) +
          " 哈夫币"
        : "1 元 = " + me.settings.rate.toLocaleString() + " 哈夫币";
  }
});
document.addEventListener("change", async (e) => {
  const el = e.target;
  if (el.dataset.index != null) {
    try {
      await api("include", {
        room: view.matches[+el.dataset.index].id,
        manual: el.value === "auto" ? null : el.value === "yes",
      });
      await dashboard();
    } catch (e) {
      error(e);
    }
  }
  if (el.name === "period" && el.value !== "custom")
    el.form.elements.first.value =
      el.value === "month"
        ? dt(today()).slice(0, 8) + "01T00:00"
        : dt(today() - Number(el.value) * 86400);
});
async function main() {
  if (path === "/") return home();
  if (["/login", "/register", "/forgot"].includes(path)) return auth();
  if (path.startsWith("/u/")) {
    await loadAgents();
    let resizeTimer;
    window.addEventListener("resize", () => {
      clearTimeout(resizeTimer);
      resizeTimer = setTimeout(publicPage, 200);
    });
    setInterval(() => {
      if (!sync.busy && !document.hidden && !modal.open && !tipButton)
        publicPage();
    }, 30000);
    return publicPage();
  }
  if (isPlatform || path === "/dashboard" || path.startsWith("/dashboard/")) {
    if (
      !isPlatform &&
      (path === "/dashboard" || section === "game" || section === "goals")
    )
      setInterval(() => {
        if (
          !sync.busy &&
          !document.hidden &&
          !modal.open &&
          !document.activeElement.matches("input,select,textarea,.column") &&
          !$("#range[data-dirty]")
        )
          dashboard().catch(error);
      }, 60000);
    return dashboard();
  }
  authPage("页面不存在", link("/", "返回首页", "primary"));
}
window.addEventListener("pageshow", (ev) => {
  if (ev.persisted) location.reload();
});
window.addEventListener("storage", (ev) => {
  if (ev.key === "hafu.logout") location.reload();
});
main().catch((e) =>
  authPage("暂时无法加载", `<p>${esc(e.message)}</p>` + link("/", "返回首页")),
);
