// The language packs as the gateway reads them (docs/discord.md, 「Language」): a language tag names its pack by
// its language, as the service reads the same variable.

import { expect, test } from "bun:test";

import { packLanguage } from "../src/settings";

test("a language tag names its pack by its language", () => {
  const named: [string | undefined, string][] = [
    [undefined, "ko"],
    ["", "ko"],
    ["ko-KR", "ko"],
    ["en-US", "en"],
    ["ja", "ja"],
    ["ja-JP", "ja"],
    ["zh", "zh-CN"],
    ["zh_TW", "zh-CN"],
    ["fr", "ko"],
  ];

  for (const [tag, pack] of named) {
    expect(packLanguage(tag)).toBe(pack);
  }
});
