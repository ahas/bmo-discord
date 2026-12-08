// The store's settling script a deployment runs before its flip (docs/boundary-api.md, 「Settings from an
// earlier release」): the DM channel it is handed is written down as the person's private room and read back,
// a second run finds it standing, and a run missing a value stops without touching the store.

import { afterAll, expect, test } from "bun:test";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { discordKey } from "../src/provider";
import { Store } from "../src/store";

const data = mkdtempSync(join(tmpdir(), "discord-settle-"));
const script = join(import.meta.dir, "../src/settle.ts");

afterAll(() => rmSync(data, { recursive: true, force: true }));

function settle(...args: string[]): { code: number | null; out: string; err: string } {
  const run = Bun.spawnSync([process.execPath, script, ...args], { stdout: "pipe", stderr: "pipe" });

  return { code: run.exitCode, out: run.stdout.toString().trim(), err: run.stderr.toString().trim() };
}

test("the channel is written down as the person's private room, once however often it runs", async () => {
  const first = settle("--data", data, "--channel", "620", "--person", "3013");
  const second = settle("--data", data, "--channel", "620", "--person", "3013");

  const store = new Store(data, async () => {});
  try {
    const chatId = await store.providerNumbers().providerChatId(discordKey, "620", "");
    const senderId = await store.providerNumbers().providerSenderId(discordKey, "3013");

    expect(first).toEqual({ code: 0, out: `settle: room ${chatId} is person ${senderId}'s private room`, err: "" });
    expect(second).toEqual(first);
    expect(await store.chats().privateRoomsOf(discordKey, senderId)).toEqual([chatId]);
  } finally {
    store.close();
  }
});

test("a run missing a value stops before it opens the store", () => {
  const folder = join(data, "untouched");
  const run = settle("--data", folder, "--channel", "620");

  expect(run.code).toBe(2);
  expect(run.err).toContain("--person");
  expect(Bun.file(join(folder, "discord.sqlite")).size).toBe(0);
});
