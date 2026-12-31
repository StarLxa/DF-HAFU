const { chromium, webkit } = require("playwright-core"),
  assert = require("node:assert/strict");
const fs = require("node:fs"),
  path = require("node:path"),
  { spawn } = require("node:child_process");
const local = path.resolve(__dirname, "../.local");
const tmp = path.join(local, "tmp");
const shots = path.join(local, "screenshots");
for (const folder of [tmp, shots])
  fs.mkdirSync(folder, { recursive: true, mode: 0o700 });
const dir = fs.mkdtempSync(path.join(tmp, "hafu-ui-"));
Object.assign(process.env, { TMPDIR: dir, TEMP: dir, TMP: dir });
const port = String(35000 + Math.floor(Math.random() * 20000)),
  base = "http://127.0.0.1:" + port;
const server = spawn("./target/debug/hafu-beta", [], {
  env: { ...process.env, HAFU_PORT: port, HAFU_DIR: dir, HAFU_OFFLINE: "1" },
});
let browser;
(async () => {
  await new Promise((resolve, reject) => {
    server.once("error", reject);
    server.once("exit", () => reject(Error("test server stopped")));
    server.stdout.once("data", resolve);
  });
  browser = process.env.CHROME
    ? await chromium.launch({ executablePath: process.env.CHROME, headless: true })
    : await webkit.launch({ headless: true });
  const p = await browser.newPage({ viewport: { width: 1360, height: 860 } });
  const debug = async () => {
    console.log(p.url(), (await p.locator("body").innerText()).slice(-350));
  };
  try {
    const errors = [];
    p.on("pageerror", (e) => errors.push(e.message));
    p.setDefaultTimeout(5500);
    const shot = async (n) =>
      p.screenshot({ path: path.join(shots, "hafu-b2-" + n + ".png") });
    async function go(path, s) {
      await p.goto(base + path);
      await p.waitForSelector(s);
    }
    const fill = async (k, v) => p.fill('input[name="' + k + '"]', v);
    const submit = async (id) => p.click("#" + id + " button.primary");
    for (const [w, h] of [
      [568, 320],
      [1360, 860],
      [390, 844],
      [320, 568],
      [820, 760],
      [844, 390],
    ]) {
      await p.setViewportSize({ width: w, height: h });
      await go("/", "main");
      await p.waitForTimeout(1250);
      if ([1360, 390].includes(w)) await shot("home" + w);
      await go("/u/demo", ".bodyrows tbody tr");
      await p.waitForTimeout(300);
      const check = await p.evaluate(() => {
        let r = document.querySelector(".bodyrows");
        return [
          document.body.scrollWidth - innerWidth,
          document.body.scrollHeight - innerHeight,
          r.scrollHeight - r.clientHeight,
          document.querySelectorAll("tbody tr").length,
        ];
      });
      console.log(w, h, check);
      await shot("demo" + w);
      assert(check.slice(0, 3).every((i) => i < 3));
      assert.equal(await p.locator(".earnHead h2").innerText(), "净收益");
      for (const days of [7, 14, 30]) {
        await p.click(`[data-act="days:${days}"]`);
        assert.equal(await p.locator(".sample").count(), days);
        assert.equal(await p.locator(".earnPlot svg path").count(), 2);
        assert.match(
          await p.locator(".earnHead small").innerText(),
          new RegExp(`近 ${days} 天累计`),
        );
        assert(
          await p
            .locator(".earnHead")
            .evaluate(
              (head) =>
                head.scrollWidth <= head.clientWidth + 1 &&
                head.querySelector("small").offsetHeight < 22,
            ),
        );
      }
      if (w === 1360 || w === 390) {
        await p.click('[data-act="detail"]');
        await p.waitForSelector("#modal[open]");
        await p.keyboard.press("Escape");
        await p.locator(".sample").last().hover();
        assert(await p.locator(".sample .readout").last().isVisible());
        await p.click("[data-act=focusRecords]");
        await p.waitForFunction(
          (n) => document.querySelectorAll(".bodyrows tbody tr").length > n,
          check[3],
        );
        assert(!(await p.isVisible(".summaryBand")));
        await p.click("[data-act=focusRecords]");
        await p.waitForSelector(".summaryBand:visible");
        await p.waitForFunction(
          (n) => document.querySelectorAll(".bodyrows tbody tr").length === n,
          check[3],
        );
        assert.equal(await p.locator(".sample").count(), 30);
      }
      await p.click("[data-act=next]");
      await p.waitForFunction(() =>
        document.querySelector(".pager").innerText.includes("第 2"),
      );
      // Paging rebuilds the board, including each button and its hit area.
      for (const selector of [
        ".pager",
        "[data-act=next]",
        ".durations",
        ".durations [aria-pressed=true]",
        "[data-act=flip]",
        ".actions a[href='/dashboard']",
      ]) {
        assert.equal(
          await p
            .locator(selector)
            .first()
            .evaluate((el) => getComputedStyle(el).touchAction),
          "manipulation",
          selector,
        );
      }
    }
    // Hit the chevron stroke, then keep tapping the disabled first-page arrow.
    const phone = await browser.newPage({
      viewport: { width: 390, height: 844 },
      isMobile: true,
      hasTouch: true,
    });
    phone.setDefaultTimeout(5000);
    await phone.goto(base + "/u/demo");
    const arrow = phone.locator("[data-act=prev]");
    await arrow.waitFor();
    await phone.waitForTimeout(300);
    for (const n of [2, 3]) {
      await phone.locator("[data-act=next]").tap();
      await phone.waitForSelector(`.pager:has-text("第 ${n} /")`);
    }
    const pages = [];
    phone.on("request", (r) => {
      if (r.url().endsWith("/api/view")) pages.push(r.postDataJSON().page);
    });
    const { x, y } = await arrow.evaluate((el) => {
      const rect = el.getBoundingClientRect();
      return { x: rect.x + rect.width / 2 - 2, y: rect.y + rect.height / 2 };
    });
    await phone.evaluate(() => {
      window.controlTaps = [];
      document.addEventListener("touchend", (e) => {
        window.controlTaps.push([e.target.tagName, e.defaultPrevented]);
      });
    });
    for (const n of [2, 1, 1, 1]) {
      await phone.touchscreen.tap(x, y);
      await phone.waitForSelector(`.pager:has-text("第 ${n} /")`);
    }
    assert(await arrow.isDisabled());
    assert.deepEqual(pages, [2, 1]);
    assert.deepEqual(
      await phone.evaluate(() => window.controlTaps),
      Array(4).fill(["BUTTON", true]),
    );
    assert.equal(await phone.evaluate(() => visualViewport.scale), 1);
    // Repeat through chart and metric replacements, then a separate dialog root.
    await phone.evaluate(() => {
      window.controlTaps = [];
    });
    for (const days of [14, 30, 7]) {
      await phone.tap(`[data-act="days:${days}"]`);
      assert.equal(await phone.locator(".sample").count(), days);
    }
    const flip = phone.locator("[data-act=flip]");
    const original = await flip.innerText();
    await flip.tap();
    assert.notEqual(await flip.innerText(), original);
    await flip.tap();
    assert.equal(await flip.innerText(), original);
    await phone.tap("[data-act=detail]");
    await phone.tap("#modal[open] [data-act=close]");
    assert(!(await phone.isVisible("#modal")));
    assert.deepEqual(
      await phone.evaluate(() => window.controlTaps),
      Array(7).fill(["BUTTON", true]),
    );
    await phone.tap(".actions a[href='/dashboard']");
    await phone.waitForSelector("#login");
    await phone.evaluate(() => {
      window.submitCount = 0;
      document.querySelector("#login").addEventListener("submit", (e) => {
        window.submitCount++;
        e.preventDefault();
        e.stopPropagation();
      });
    });
    await phone.tap("#login button.primary");
    assert.equal(await phone.evaluate(() => window.submitCount), 0);
    await phone.fill("#login [name=name]", "touchtest");
    await phone.fill("#login [name=password]", "example-only");
    await phone.tap("#login button.primary");
    assert.equal(await phone.evaluate(() => window.submitCount), 1);

    // Use a fixed loss and a missing day to check both series and period boundaries.
    await p.setViewportSize({ width: 320, height: 568 });
    await p.route("**/api/view", async (route) => {
      const response = await route.fetch(),
        v = await response.json();
      v.day = Date.UTC(2026, 11, 15, 16) / 1000;
      v.trend = [
        ["2026-12-09", 3000000, 1],
        ["2026-12-14", 50000000, 2],
        ["2026-12-16", -7440000, 1],
      ];
      await route.fulfill({ response, json: v });
    });
    await go("/u/demo", ".earnPlot");
    await p.click('[data-act="days:7"]');
    assert.match(
      await p.locator(".earnHead small").innerText(),
      /近 7 天累计\s*\+42\.56M/,
    );
    assert.match(
      await p.locator(".sample").nth(5).getAttribute("aria-label"),
      /无常规对局，累计净收益 \+50,000,000/,
    );
    await p.locator(".sample").last().focus();
    const readout = p.locator(".sample .readout").last();
    assert.match(await readout.innerText(), /−7,440,000/);
    assert.match(await readout.innerText(), /\+42,560,000/);
    assert.notEqual(
      await p.locator(".netLine").getAttribute("d"),
      await p.locator(".totalLine").getAttribute("d"),
    );
    await p.click('[data-act="days:14"]');
    assert.match(await p.locator(".earnHead small").innerText(), /\+45\.56M/);
    await p.unroute("**/api/view");
    await p.setViewportSize({ width: 844, height: 390 });
    // A stale preference from an older build must not affect a new page.
    await p.evaluate(() => localStorage.setItem("hafu.flip", "1"));
    let incomeDay = "yesterday";
    await p.route("**/api/view", async (route) => {
      const response = await route.fetch();
      const v = await response.json();
      v.today = v.yesterday = 0;
      v.defaultIncomeDay = incomeDay;
      await route.fulfill({ response, json: v });
    });
    const income = p.locator("[data-act=flip]");
    await go("/u/demo", "[data-act=flip]");
    await p.waitForTimeout(250);
    assert.match(await income.innerText(), /昨日净收益/);
    await income.click();
    assert.match(await income.innerText(), /今日净收益/);
    await p.click("[data-act=next]");
    await p.waitForSelector('.pager:has-text("第 2")');
    assert.match(await income.innerText(), /今日净收益/);
    await p.reload();
    assert.match(await income.innerText(), /昨日净收益/);
    incomeDay = "today";
    await p.evaluate(() => localStorage.setItem("hafu.flip", "0"));
    await p.reload();
    assert.match(await income.innerText(), /今日净收益/);
    await income.click();
    assert.match(await income.innerText(), /昨日净收益/);
    await p.reload();
    assert.match(await income.innerText(), /今日净收益/);
    await p.unroute("**/api/view");
    let requests = [];
    let stale = true,
      needsProof = false;
    await p.route("**/api/view", async (route) => {
      const response = await route.fetch(),
        v = await response.json();
      await route.fulfill({
        response,
        json: { ...v, sync: true, autoSync: stale, required: needsProof },
      });
    });
    await p.route("**/api/sync", async (route) => {
      requests.push(route.request().postDataJSON().visit);
      await new Promise((resolve) => setTimeout(resolve, 400));
      await route.fulfill({ json: { ok: true, added: 2 } });
    });
    await go("/u/demo", '[data-phase="loading"]');
    await p.waitForSelector('[data-phase="done"]');
    await p.click("[data-act=next]");
    await p.waitForTimeout(400);
    assert.deepEqual(requests, [true]);
    stale = false;
    await go("/u/demo", '[data-act="sync"]');
    await p.click('[data-act="sync"]');
    await p.waitForSelector('[data-phase="done"]');
    assert.deepEqual(requests, [true, false]);
    assert.equal(await p.innerText("#toast"), "");
    await p.unroute("**/api/sync");
    await p.evaluate(() => {
      window.shownCount = 0;
      window.TencentCaptcha = class {
        constructor(id, callback) {
          this.callback = callback;
        }
        show() {
          window.shownCount++;
          this.callback({ ret: 0, ticket: "demo", randstr: "test" });
        }
      };
    });
    await p.route("**/api/sync", async (route) => {
      needsProof = true;
      await route.fulfill({ json: { ok: false, required: true } });
    });
    await p.route("**/api/verify", async (route) => {
      needsProof = false;
      await route.fulfill({ json: { ok: true, added: 0 } });
    });
    await p.click('[data-act="sync"]');
    await p.waitForSelector('button[data-phase="done"]:has-text("已同步")');
    assert.equal(await p.evaluate(() => window.shownCount), 1);
    assert.equal(await p.innerText("#toast"), "");
    await p.unroute("**/api/verify");
    await p.unroute("**/api/view");
    await p.unroute("**/api/sync");
    await p.setViewportSize({ width: 1260, height: 860 });
    const n = "tide",
      pw = "test-user-" + Date.now();
    await go("/register", "#register");
    await fill("name", n);
    await fill("password", pw);
    await fill("repeat", pw);
    await submit("register");
    for (const key of ["q1", "q2", "a1", "a2"]) await fill(key, "测试" + key);
    await submit("complete");
    await p.waitForSelector("#range");
    await p.waitForSelector("[data-act=qr]");
    await shot("unbound");
    // Exercise the personal and platform consoles with the disposable local account.
    await phone.reload();
    await phone.fill("#login [name=name]", n);
    await phone.fill("#login [name=password]", pw);
    await phone.tap("#login button.primary");
    await phone.waitForSelector(".trend");
    await phone.tap('[data-act="period:30"]');
    assert.equal(
      await phone.getAttribute('[data-act="period:30"]', "aria-pressed"),
      "true",
    );
    assert.match(
      await phone.innerText(".trend .nodata"),
      /近 30 天暂无常规对局/,
    );
    await phone.goto(base + "/admin/settings");
    await phone.tap('[data-act="cadence:120"]');
    assert.equal(await phone.inputValue("[name=interval]"), "120");
    await phone.tap("[data-act=resetConfig]");
    assert.equal(await phone.inputValue("[name=interval]"), "60");
    assert(await phone.isDisabled("#config button.primary"));
    await phone.close();
    let expired = false;
    await p.route("**/api/me", async (route) => {
      const response = await route.fetch();
      const me = await response.json();
      me.online = true;
      const at = Math.floor(Date.now() / 1000);
      me.names = ["tide"];
      me.first = at - 86400 * 15;
      me.identity = { name: "潮汐", masked: "••••258", at: at - 8000 };
      me.asset = { level: 60, at: at - 190 };
      me.lastSuccess = at - 540;
      me.renewal.logs = [
        [
          at - 190,
          me.uid,
          "自动维护",
          true,
          "已复用原授权，角色和战绩已核对 · 业务票已更新",
        ],
        [at - 3700, me.uid, "授权检查", true, "网页检查通过，授权有效"],
      ];
      me.stats = {
        battle: at - 540,
        reason: expired ? "游戏授权过期" : "更新完成",
        check: expired ? "请重新扫码" : "已复用原授权，角色和战绩已核对",
        expired: expired ? at : null,
        login: at - 8000,
        assetStatus: "已更新",
        checked: at - 190,
      };
      me.renewal.queue = [{ due: at + 3410, failures: 0 }];
      me.renewal.counts = [12, 12];
      me.stats.web = {
        check: {
          at: 1797341865,
          result: "通过",
          change: "已签发",
          sent: true,
          init: 1797341865,
          refresh: 3000,
          valid: 7200,
        },
      };
      await route.fulfill({ response, json: me });
    });
    await p.route("**/api/view", async (route) => {
      const response = await route.fetch({
        postData: JSON.stringify({ name: "demo", size: 7 }),
      });
      const v = await response.json(),
        now = Math.floor(Date.now() / 1000);
      v.trend = [-145, 580, 360, 840, -270, 721, 490].map((x, i) => [
        new Date((now + 28800 - (6 - i) * 86400) * 1000)
          .toISOString()
          .slice(0, 10),
        x * 10000,
        10,
        6,
      ]);
      await route.fulfill({ response, json: v });
    });
    for (const width of [1360, 1024, 390, 320]) {
      await p.setViewportSize({ width, height: 860 });
      await go("/dashboard/game", "#range");
      assert(
        await p.evaluate(() => document.body.scrollWidth <= innerWidth + 1),
      );
      await shot("web" + width);
      assert(await p.isDisabled("#range button"));
      await fill("first", "2099-01-01T00:00");
      assert(await p.isDisabled("#range button"));
      await fill("first", "2022-06-01T00:00");
      assert(await p.isEnabled("#range button"));
      await p.click('[data-act="gameTab:auth"]');
      assert(await p.isVisible('[data-act="auth-refresh"]'));
      await p.click('[data-act="gameTab:web"]');
      const text = await p.locator("main").innerText();
      for (const label of ["已签发", "50 分钟", "120 分钟"])
        assert(text.includes(label), label);
      assert(
        await p.evaluate(() => document.body.scrollWidth <= innerWidth + 1),
      );
      await p.click('[data-act="gameTab:log"]');
      await go("/dashboard", ".trend .column");
      assert.equal(await p.locator(".column").count(), 7);
      await shot("overview" + width);
      await p.click('[data-act="period:30"]');
      assert.equal(await p.locator(".column").count(), 30);
      assert(
        await p.evaluate(() => document.body.scrollWidth <= innerWidth + 1),
      );
      expired = true;
      await go("/dashboard/game", ".connection .bad");
      assert(await p.isVisible(".connection [data-act=qr]"));
      await shot("expired" + width);
      expired = false;
    }
    await p.unroute("**/api/view");
    await p.unroute("**/api/me");
    await p.setViewportSize({ width: 1260, height: 860 });
    await go("/dashboard/goals", "[data-act=new]");
    await p.click("[data-act=new]");
    await fill("title", "冲刺 100M");
    await fill("amount", "100000000");
    await submit("goalForm");
    await p.waitForSelector("[data-act=increase]");
    await shot("goal");
    await p.click("[data-act=increase]");
    await fill("amount", "50000000");
    await submit("goalForm");
    await p.waitForSelector("text=150.00M");
    await p.click("[data-act=edit]");
    await fill("title", "新标题");
    await submit("edit");
    await p.waitForSelector("text=新标题");
    await go("/admin", ".platform .stat");
    assert.equal(await p.locator('.sidebar a[href^="/dashboard"]').count(), 0);
    await shot("platform");
    await go("/admin/users", "#search");
    await shot("members");
    await p.click('[data-act="filterGroup:issue"]');
    await p.waitForSelector("text=没有符合条件的用户");
    assert.equal(await p.inputValue("#memberFilter"), "issue");
    await p.selectOption("#memberFilter", "disabled");
    await p.waitForSelector("text=没有符合条件的用户");
    await p.selectOption("#memberFilter", "all");
    await p.fill("#search", "nomatch999999");
    await p.waitForSelector("text=没有符合条件的用户");
    await p.fill("#search", "10001");
    await p.click('[data-act="member:10001"]');
    await p.waitForSelector("text=有效登录会话");
    await p.keyboard.press("Escape");
    await p.setViewportSize({ width: 390, height: 844 });
    assert(
      await p.evaluate(
        () => document.documentElement.scrollWidth <= innerWidth,
      ),
    );
    await p.setViewportSize({ width: 1360, height: 860 });
    for (const k of ["sync", "names", "maps", "audit", "renewal"])
      await go("/admin/" + k, ".platform main");
    await go("/admin/maps", "#mapTiles");
    await p.fill('[data-search="mapTiles"]', "3931");
    assert.equal(await p.locator(".mapTile:visible").count(), 1);
    await p.fill('[data-search="mapTiles"]', "不存在的名称");
    await p.waitForSelector("#mapTilesEmpty");
    await go("/admin/settings", "#config");
    assert.equal(await p.inputValue("[name=interval]"), "60");
    await shot("admin");
    for (const width of [1024, 820, 390, 320]) {
      await p.setViewportSize({ width, height: 844 });
      assert(
        await p.evaluate(() => document.body.scrollWidth <= innerWidth + 1),
        "settings " + width,
      );
      await shot("admin" + width);
    }
    await p.setViewportSize({ width: 1360, height: 860 });
    assert(await p.isDisabled("#config button.primary"));
    await fill("interval", "9");
    assert(await p.isDisabled("#config button.primary"));
    await p.click('[data-act="cadence:120"]');
    assert.match(await p.innerText("#authSummary"), /2 小时/);
    await p.click("[data-act=resetConfig]");
    assert(await p.isDisabled("#config button.primary"));
    assert(await p.isDisabled("[data-act=resetConfig]"));
    await p.click("[name=signup]");
    await p.fill("[name=notice]", "维护公告");
    await p.click('[data-act="cadence:30"]');
    await submit("config");
    await p.waitForSelector("text=当前配置已生效");
    await go("/admin/settings", "#config");
    assert.equal(await p.inputValue("[name=interval]"), "30");
    assert.equal(await p.inputValue("[name=notice]"), "维护公告");
    assert(!(await p.isChecked("[name=signup]")));
    await go("/dashboard/homepage", "#settings");
    await p.selectOption("[name=visibility]", "public");
    await fill("alias1", "b" + n);
    await submit("settings");
    await p.waitForSelector('[data-act="copy:b' + n + '"]');
    await go("/u/b" + n, ".metrics");
    assert((await p.textContent("body")).includes("150.00M"));
    for (const w of [1280, 390]) {
      await p.setViewportSize({ width: w, height: w > 500 ? 860 : 844 });
      for (const [page, selector] of [
        ["", ".metrics"],
        ["/matches", "#rules"],
        ["/security", "[data-act=password]"],
        ["/homepage", "#settings"],
        ["/game", "#range"],
        ["/goals", "[data-act=increase]"],
      ]) {
        await go("/dashboard" + page, selector);
        assert(
          await p.evaluate(() => document.body.scrollWidth <= innerWidth + 1),
          page,
        );
      }
    }
    for (const section of [
      "",
      "users",
      "sync",
      "renewal",
      "names",
      "maps",
      "audit",
      "settings",
    ]) {
      await go("/admin/" + section, ".platform main");
      assert(
        await p.evaluate(() => document.body.scrollWidth <= innerWidth + 1),
        section,
      );
    }
    await p.click("[data-act=logout]");
    await p.waitForSelector("#login");
    await fill("name", n);
    await fill("password", pw);
    await submit("login");
    await p.waitForSelector(".sidebar");
    assert.deepEqual(errors, []);
    console.log("Browser tests passed");
  } catch (e) {
    await debug();
    throw e;
  }
})()
  .finally(async () => {
    try {
      await browser?.close();
    } finally {
      if (server.pid && server.exitCode === null && !server.signalCode) {
        const stopped = new Promise((resolve) => server.once("exit", resolve));
        server.kill();
        await stopped;
      }
      fs.rmSync(dir, { recursive: true, force: true });
    }
  })
  .catch((e) => {
    console.error(e.message);
    process.exitCode = 1;
  });
