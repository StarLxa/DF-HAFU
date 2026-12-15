import { $, btn, icon, esc } from "./ui.js";
export function adminSettings(a) {
  const c = a.config;
  return `<form id="config">
  <div class="taskPair">
   <section class="card task syncTask">
    <div class="spread"><h2>${icon("sync")}战绩同步</h2><small>访问时触发</small></div>
    <p>打开账本或个人后台时，检查上次成功同步的时间。</p>
    <div class="visitRule"><strong>30 <span>分钟</span></strong><span>超过此间隔<br>自动更新战绩和资产</span></div>
    <small>无人访问时暂停同步。访客同步权限由账本主人设置。</small>
   </section>
   <section class="card task authTask">
    <div class="spread"><h2>${icon("shield")}WeGame 授权检查</h2><small>全天运行</small></div>
    <p>检查登录是否有效，确认失效后才尝试重新登录。</p>
    <div class="taskFields"><label>检查间隔<span class="minuteInput"><input name="interval" type="number" min="15" max="720" required inputmode="numeric" value="${a.renewal.interval}" aria-describedby="authSummary"><span>分钟</span></span></label><div class="picks">${[30, 60, 120].map((n) => btn(n + " 分", "cadence:" + n, "tiny")).join("")}</div></div>
    <div class="taskSummary" id="authSummary" aria-live="polite"></div>
    <small>可填 15–720 分钟。保存后生效，授权检查不导入对局。</small>
   </section>
  </div>
  <section class="card portal">
    <div class="registration"><div><h2>${icon("user")}新用户注册</h2><p>关闭后，已有用户仍可登录和使用账本。</p></div>
    <label class="switch"><span></span><input type="checkbox" role="switch" aria-label="允许新用户注册" name="signup" ${c.signup ? "checked" : ""}></label></div>
    <label class="notice"><span class="spread"><strong>${icon("notice")}首页公告</strong><small id="noticeCount"></small></span><textarea rows="2" name="notice" maxlength="300" placeholder="输入所有访客都能看到的消息，留空则隐藏公告。">${esc(c.notice)}</textarea></label>
  </section>
  <div class="saveRow"><div><div role="alert" class="empty error"></div><small id="configState" aria-live="polite"></small></div>
    <div class="actions">${btn("撤销更改", "resetConfig", "ghost")}<button class="primary" type="submit">保存设置</button></div>
  </div></form>`;
}
export function updateSettings(f) {
  const { interval, signup, notice } = f.elements;
  const gap = interval.valueAsNumber;

  const validGap = interval.validity.valid;
  const span = (n) => (n % 60 ? n + " 分钟" : n / 60 + " 小时");
  const summarize = (id, msg, valid) => {
    const output = $(id);
    output.classList.toggle("invalid", !valid);
    output.textContent = msg;
  };
  summarize(
    "#authSummary",
    validGap ? `每 ${span(gap)} 检查一次` : "请填写 15–720 之间的整数",
    validGap,
  );
  for (const b of f.querySelectorAll(".picks button"))
    b.setAttribute("aria-pressed", String(b.dataset.act === "cadence:" + gap));
  $(".switch span").textContent = signup.checked ? "已开放" : "已关闭";
  $("#noticeCount").textContent = notice.value.length + " / 300";
  const dirty =
    [interval, notice].some((el) => el.value !== el.defaultValue) ||
    signup.checked !== signup.defaultChecked;
  f.querySelector("[data-act=resetConfig]").disabled = !dirty;
  f.querySelector("[type=submit]").disabled = !dirty || !validGap;
  $("#configState").textContent = dirty
    ? "尚未保存 · 更改将应用到全平台"
    : "当前配置已生效";
  f.querySelector(".error").textContent = "";
}
