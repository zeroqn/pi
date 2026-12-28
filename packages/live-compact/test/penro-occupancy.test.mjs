import assert from "node:assert/strict";
import test from "node:test";
import { settings } from "../src/penro-route.js";
import { PenroSessionController } from "../src/penro-session.js";

const text = value => [{ type: "text", text: value }];
const items = [
  { sourceId: "old", message: { role: "assistant", content: text("old work".repeat(500)) } },
  { sourceId: "user", message: { role: "user", content: "Continue" } },
  { sourceId: "tail", message: { role: "assistant", content: text("current work".repeat(500)) } },
];

function session(tokens, target, contextWindow = 1000000) {
  const usage = { tokens, contextWindow };
  const ctx = { getContextUsage: () => usage };
  const config = settings({ PI_LIVE_COMPACT_FOLD_TARGET: target, PI_LIVE_COMPACT_FOLD_CONSERVATISM: "100000" });
  const c = new PenroSessionController(config, () => {}).configure(ctx);
  return { c, usage, ctx };
}

test("fold target parsing, opt out and malformed fallback", () => {
  assert.equal(settings({}).foldTarget, 30);
  assert.equal(settings({ PI_LIVE_COMPACT_FOLD_TARGET: "45%" }).foldTarget, 45);
  assert.equal(settings({ PI_LIVE_COMPACT_FOLD_TARGET: " 12.5% " }).foldTarget, 12.5);
  for (const value of ["off", "OFF", "0", "0%"]) {
    assert.equal(settings({ PI_LIVE_COMPACT_FOLD_TARGET: value }).foldTarget, 0);
  }
  for (const value of ["", "bogus", "-5%", "101%", "30"]) {
    assert.equal(settings({ PI_LIVE_COMPACT_FOLD_TARGET: value }).foldTarget, 30);
  }
});

test("the full window drives soft pressure without authorizing the active turn", () => {
  const { c, usage, ctx } = session(249999);
  assert.equal(c.notice(items), undefined);
  for (const [tokens, instruction] of [
    [250000, /Approaching/], [300000, /Prioritize/], [400000, /High context/],
    [350000, /High context/], [300000, /Prioritize/], [600000, /Reduce context now/],
  ]) {
    usage.tokens = tokens;
    c.onUserTurn();
    c.observe({});
    const notice = c.configure(ctx).notice(items);
    assert.match(notice, instruction);
    assert.doesNotMatch(notice, /Low headroom/);
    assert.deepEqual(c.grant.decision.authorizedIds, ["rold"]);
    assert.equal(c.grant.bypass, false);
    assert.equal(c.notice(items), notice);
    assert.equal(c.policy.lastUrgentHeadroom, undefined);
  }
  c.onNativeCompacted();
  usage.tokens = 350000;
  assert.equal(c.configure(ctx).notice(items), undefined);
  c.observe({});
  assert.match(c.notice(items), /Prioritize/);
  assert.equal(session(650000).c.notice(items.slice(1)), undefined);
});

test("custom and disabled targets, missing window and measured history", () => {
  assert.equal(session(650000, "off").c.notice(items), undefined);
  assert.equal(session(399999, "45%").c.notice(items), undefined);
  assert.match(session(400000, "45%").c.notice(items), /Approaching/);
  assert.match(session(450000, "45%").c.notice(items), /Prioritize/);
  assert.equal(session(80000, "30%", null).c.notice(items), undefined);
  const { c } = session(1, "30%", 100000);
  const projected = [{ sourceId: "large", message: { role: "assistant", content: text("x".repeat(128000)) } }, ...items];
  assert.match(c.notice(projected), /Prioritize/);
});

test("high and rapid pressure bound ignored notices, not the physical emergency path", () => {
  for (const [tokens, expected] of [
    [350000, [0, 9, 26]], [450000, [0, 9, 18, 27]], [650000, [0, 5, 10, 15, 20, 25]],
  ]) {
    const { c } = session(tokens);
    const delivered = [];
    for (let step = 0; step < 30; step++) {
      if (c.notice(items)) delivered.push(step);
      c.observe({});
    }
    assert.deepEqual(delivered, expected);
  }
  assert.match(session(995000).c.notice(items), /Low headroom/);
});

test("rising pressure shortens an existing backoff but never the first four quiet requests", () => {
  const { c, ctx, usage } = session(350000);
  assert.ok(c.notice(items));
  usage.tokens = 650000;
  for (let i = 0; i < 4; i++) {
    c.observe({});
    assert.equal(c.configure(ctx).notice(items), undefined);
  }
  c.observe({});
  assert.match(c.notice(items), /Reduce context now/);
});

test("soft pressure does not consume suppressed rent or bypass the post-fold gap", () => {
  const { c } = session(650000);
  c.postFoldUntil = 8;
  for (let i = 0; i < 8; i++) {
    const rent = c.policy.rentDone;
    assert.equal(c.notice(items), undefined);
    assert.ok(c.policy.rentDone > rent);
    c.observe({});
  }
  assert.match(c.notice(items), /rold/);
});

test("a tiny completed group cannot block a profitable upstream fold in the active turn", () => {
  const work = (sourceId, tokens) => ({ sourceId, message: { role: "assistant", content: text("word".repeat(tokens)) } });
  const history = [work("tiny", 2), items[1], work("a", 160000), work("b", 160000), items[2]];
  for (const target of ["off", "30%"]) {
    const c = new PenroSessionController(settings({
      PI_LIVE_COMPACT_FOLD_TARGET: target, PI_LIVE_COMPACT_FOLD_CONSERVATISM: "0.001",
    }), () => {}).configure({ getContextUsage: () => ({ contextWindow: 1000000, tokens: 450000 }) });
    assert.match(c.notice(history), /ra\.\.rb/);
    assert.deepEqual(c.grant.decision.authorizedWorkIds, ["ra", "rb"]);
  }
});
