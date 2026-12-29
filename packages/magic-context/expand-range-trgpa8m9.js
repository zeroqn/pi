import"./index-1vkx1s1w.js";
import"./index-0h2mkab2.js";
import"./index-cmjan4v7.js";
import"./index-4wr4v5zx.js";
import {
  extractTexts2,
  estimateTokens2,
  normalizeText2
} from "./index-dwz6wm5p.js";
import"./index-c5tx64nk.js";
import"./index-0g4txf1t.js";
import"./index-3bqde3gk.js";
import"./index-8sqebjzk.js";
import"./index-vt02ea9v.js";
import"./index-q04axt2a.js";
import"./index-2f35xa72.js";
import"./index-jpcm72zd.js";
import {
  askAnswerLines,
  withRawMessageProvider2,
  cleanUserText2,
  readSessionChunk2
} from "./index-tmcjp9fp.js";
import"./index-31ycrh92.js";
import"./index-9zffqaza.js";
import {
  rawMessagePage2
} from "./index-a6pbxyfr.js";
import"./index-66yefhbk.js";

// ../plugin/src/v2/hooks/expand-range.ts
function recoverText(parts, tokenBudget) {
  const raw = extractTexts2(parts);
  const text = [...raw.map(cleanUserText2), ...raw.flatMap(askAnswerLines)].map(normalizeText2).filter(Boolean).join(" / ");
  if (estimateTokens2(text) <= tokenBudget)
    return text;
  const ending = "… [truncated]";
  let low = 0;
  let high = text.length;
  while (high - low > 1) {
    const mid = Math.floor((high + low) / 2);
    if (estimateTokens2(text.slice(0, mid) + ending) <= tokenBudget)
      low = mid;
    else
      high = mid;
  }
  return text.slice(0, low) + ending;
}
function readV2ExpandRange(reader, sessionID, start, end, tokenBudget) {
  const from = Math.max(1, start - 1);
  return reader.withReadSnapshot(() => {
    const { rows, imported } = reader.expandMessageRange(sessionID, from, end);
    const messages = rawMessagePage2(rows, from - 1);
    const chunk = withRawMessageProvider2(sessionID, {
      readMessages: () => messages,
      getMessageCount: () => messages.at(-1)?.ordinal ?? 0
    }, () => readSessionChunk2(sessionID, tokenBudget, start, end + 1, { expand: false }));
    const recovered = [];
    if (!chunk.text || imported.length === 0)
      return { chunk, recovered };
    const firstSeq = rows[start - from]?.seq ?? Infinity;
    const nextSeq = rows[chunk.endIndex - from + 1]?.seq ?? Infinity;
    const visible = imported.filter(({ seq }) => seq > firstSeq && seq < nextSeq);
    if (visible.length === 0)
      return { chunk, recovered };
    const legacyParts = reader.expandImportedUserParts(visible.map(({ id }) => id));
    let nextNumbered = 1;
    for (const { id, seq } of visible) {
      const parts = legacyParts.get(id);
      const text = parts && recoverText(parts, tokenBudget);
      if (!text)
        continue;
      while ((rows[nextNumbered]?.seq ?? Infinity) < seq)
        nextNumbered++;
      const ordinal = from + nextNumbered - 1;
      recovered.push(`Not numbered, written by the user after message ${ordinal} (OpenCode's conversion replaced it with an old compaction record):
U: ${text}`);
    }
    return { chunk, recovered };
  });
}
export {
  readV2ExpandRange
};
