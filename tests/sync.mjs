// Run with ./df node --test tests/sync.mjs. No browser or network required.
import { test } from "node:test";
import assert from "node:assert/strict";

let buttons;
globalThis.location = { pathname: "/u/test" };
globalThis.document = {
  querySelector: () => null,
  querySelectorAll: () => buttons,
};
const { createSync } = await import("../web/sync.js");

function setup(t) {
  t.mock.timers.enable({ apis: ["Date", "setTimeout"], now: 100000 });
  buttons = ["同步", "同步战绩"].map((textContent) => ({
    textContent,
    dataset: {},
    setAttribute(k, v) {
      this[k] = v;
    },
  }));
  const messages = [],
    requests = [];
  let response,
    refreshes = 0,
    verified = 0,
    channel;
  globalThis.BroadcastChannel = class {
    constructor() {
      channel = this;
    }
    postMessage(data) {
      messages.push(data);
    }
  };
  globalThis.fetch = async (path, options) => {
    requests.push({ path, ...JSON.parse(options.body) });
    return {
      ok: !response.status,
      status: response.status,
      json: async () => response,
    };
  };
  const sync = createSync({
    name: () => "test",
    refresh: async () => {
      refreshes++;
    },
    challenge: async () => {
      verified++;
    },
  });
  return {
    sync,
    requests,
    messages,
    respond(data) {
      response = data;
    },
    get channel() {
      return channel;
    },
    get refreshes() {
      return refreshes;
    },
    get verified() {
      return verified;
    },
  };
}

test("page reload and timer drift use server wait, last second unlocks both controls", async (t) => {
  const ctx = setup(t);
  ctx.sync.render({ sync: true, syncWaitMs: 41800 });
  for (const b of buttons) {
    assert.equal(b.disabled, true);
    assert.equal(b.dataset.phase, "cooldown");
    assert.match(b.innerHTML, /42s$/);
  }
  await ctx.sync.run();
  assert.equal(ctx.requests.length, 0);
  t.mock.timers.tick(41799);
  assert.match(buttons[0].innerHTML, /1s$/);
  t.mock.timers.tick(1);
  assert.equal(buttons[0].disabled, false);
  assert.match(buttons[0].innerHTML, /同步$/);
  assert.match(buttons[1].innerHTML, /同步战绩$/);
});

test("one visit sync, no repeat on rerender, cross-tab event only invalidates cached view", async (t) => {
  const ctx = setup(t);
  ctx.respond({ ok: true, added: 3, syncWaitMs: 59700 });
  ctx.sync.render({ sync: true, autoSync: true });
  await new Promise((resolve) => setImmediate(resolve));
  ctx.sync.render({ sync: true, autoSync: true, syncWaitMs: 59500 });
  await ctx.sync.run();
  assert.equal(ctx.requests.length, 1);
  assert.equal(ctx.requests[0].visit, true);
  assert.deepEqual(ctx.messages, ["updated"]);
  assert.match(buttons[0].title, /新增 3 局/);
  assert.equal(buttons[1].disabled, true);
  ctx.channel.onmessage();
  assert.equal(ctx.refreshes, 2);
  assert.equal(ctx.requests.length, 1);
});

test("stale tab and legacy local 429 use a neutral countdown", async (t) => {
  const ctx = setup(t);
  ctx.sync.render({ sync: true });
  ctx.respond({ ok: true, skipped: true, syncWaitMs: 9500 });
  await ctx.sync.run();
  assert.equal(buttons[0].dataset.phase, "cooldown");
  assert.equal(ctx.messages.length, 0);
  t.mock.timers.tick(9500);
  ctx.respond({ status: 429, error: "请在 7 秒后重试" });
  await ctx.sync.run();
  assert.match(buttons[0].innerHTML, /7s$/);
  assert.equal(buttons[0].dataset.phase, "cooldown");
  t.mock.timers.tick(7000);
  ctx.respond({ status: 429, error: "腾讯请求受限，请稍后重试" });
  await ctx.sync.run();
  assert.equal(buttons[0].dataset.phase, "failed");
  assert.match(buttons[0].innerHTML, /请求受限$/);
});

test("verification is not blocked and only an expired session shows expiry", async (t) => {
  const ctx = setup(t);
  ctx.sync.render({ sync: true, syncWaitMs: 4000 });
  ctx.respond({ ok: false, required: true });
  await ctx.sync.run(false, { ticket: "test" });
  assert.equal(ctx.requests[0].path, "/api/verify");
  assert.equal(ctx.verified, 1);
  ctx.respond({ ok: false, message: "战绩暂时无法更新，请稍后重试" });
  await ctx.sync.run();
  assert.doesNotMatch(buttons[0].title, /授权/);
  ctx.respond({
    ok: false,
    expired: true,
    message: "游戏授权已过期，请重新扫码",
  });
  await ctx.sync.run();
  assert.match(buttons[0].innerHTML, /授权已过期$/);
});
