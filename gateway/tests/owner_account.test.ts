// The owner's account against a stand-in Discord (docs/discord.md, 「The owner's account」): the gateway confirms
// the account with its own call, a room is offered the owner's voices only while it is confirmed, a
// `human-avatar` send goes out behind the send's own prefix and a `human-reader` send exactly as given, both on
// the bare user token, while the bot account's send keeps its `Bot ` scheme; a prefix a send carried is learnt,
// so a line from the owner's account beginning with it is the agent's, after a restart too.

import { afterAll, beforeAll, expect, test } from "bun:test";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { Refusal } from "../src/chat";
import { discordConfig } from "../src/config";
import { holdChatMachine } from "../src/machine";
import { confirmOwner } from "../src/owner";
import { botAccount } from "../src/config";
import { discordKey, discordProvider, handleDiscordMessage } from "../src/provider";
import { Service } from "../src/seam";
import { Store } from "../src/store";

import type { DiscordConfig } from "../src/config";
import type { HandedMessage } from "../src/chat";

const ownerId = "1001";
const botId = "2002";
const ownerToken = `${btoa(ownerId)}.example.owner`;
const botToken = `${btoa(botId)}.example.bot`;
const channelId = "555";

// What the stand-in answers the current-user call with, and every message posted to it.
let whoAmI: { status: number; id: string } = { status: 200, id: ownerId };
const posted: { authorization: string | null; body: Record<string, unknown> }[] = [];
// Every message handed over: the store's own lines through its callback, the rest through the service, which
// the same stand-in stands for.
const handed: HandedMessage[] = [];

const discord = Bun.serve({
  hostname: "127.0.0.1",
  port: 0,
  async fetch(request) {
    const path = new URL(request.url).pathname;

    if (path === "/users/@me") {
      return whoAmI.status === 200
        ? Response.json({ id: whoAmI.id })
        : Response.json({ message: "401: Unauthorized" }, { status: whoAmI.status });
    }

    if (request.method === "GET" && path === `/channels/${channelId}`) {
      return Response.json({ id: channelId, name: "general" });
    }

    if (request.method === "POST" && path === `/channels/${channelId}/messages`) {
      posted.push({ authorization: request.headers.get("authorization"), body: await request.json() as Record<string, unknown> });

      return Response.json({ id: String(9000 + posted.length) });
    }

    if (request.method === "PUT" && path.startsWith("/rooms/")) {
      const message = await request.json() as HandedMessage;

      handed.push(message);

      return Response.json(message);
    }

    return new Response("no route", { status: 404 });
  },
});

const folder = mkdtempSync(join(tmpdir(), "discord-owner-"));
const store = new Store(folder, async (kept) => {
  handed.push(kept.message);
});
let chatId = 0;

function config(): DiscordConfig {
  const read = discordConfig();

  if (read === null) {
    throw new Error("the test's environment sets the bot token");
  }

  return read;
}

beforeAll(async () => {
  Object.assign(process.env, {
    BMO_DISCORD_API_URL: `http://127.0.0.1:${discord.port}`,
    BMO_DISCORD_TOKEN: botToken,
    BMO_DISCORD_OWNER_ID: ownerId,
    BMO_DISCORD_OWNER_TOKEN: ownerToken,
    BMO_DISCORD_OWNER_PACE_MS: "0",
    BMO_DISCORD_SENDER_NAME: "tester",
  });
  delete process.env.BMO_DISCORD_OWNER_CHANNEL;
  holdChatMachine({ archive: store });
  chatId = await store.providerNumbers().providerChatId(discordKey, channelId, "");
  await store.chats().markOwnerHeard(discordKey, chatId);
});

afterAll(() => {
  void discord.stop(true);
  store.close();
  rmSync(folder, { recursive: true, force: true });
});

test("the owner's account stands confirmed only as the account its settings name", async () => {
  whoAmI = { status: 200, id: ownerId };
  expect(await confirmOwner(config())).toEqual({ confirmed: true, reason: null });
  expect(discordProvider.ownerAccount()).toEqual({ confirmed: true, reason: null });
  expect((await discordProvider.room(chatId))?.modes).toEqual(["bot-account", "human-reader", "human-avatar"]);

  whoAmI = { status: 200, id: "3003" };
  expect(await confirmOwner(config())).toEqual({
    confirmed: false,
    reason: "BMO_DISCORD_OWNER_TOKEN is not the account BMO_DISCORD_OWNER_ID names",
  });
  expect((await discordProvider.room(chatId))?.modes).toEqual(["bot-account"]);

  whoAmI = { status: 401, id: "" };
  expect(await confirmOwner(config())).toEqual({ confirmed: false, reason: "Discord refused BMO_DISCORD_OWNER_TOKEN with 401" });

  delete process.env.BMO_DISCORD_OWNER_TOKEN;
  expect(await confirmOwner(config())).toEqual({ confirmed: false, reason: "BMO_DISCORD_OWNER_TOKEN not set" });
  process.env.BMO_DISCORD_OWNER_TOKEN = ownerToken;
});

test("a human-avatar send carries the prefix and a human-reader send carries none", async () => {
  whoAmI = { status: 200, id: ownerId };
  await confirmOwner(config());
  posted.length = 0;

  const text = { roomId: chatId, kind: "text", fields: { text: "hello" }, prefix: "[agent]" } as const;

  await discordProvider.send({ ...text, mode: "human-avatar" });
  await discordProvider.send({ ...text, mode: "human-reader" });
  await discordProvider.send({ ...text, mode: "bot-account" });

  expect(posted.map((one) => [one.authorization, one.body.content])).toEqual([
    [ownerToken, "[agent] hello"],
    [ownerToken, "hello"],
    [`Bot ${botToken}`, "hello"],
  ]);
  expect(typeof posted[0]?.body.nonce).toBe("string");

  const unmarked = discordProvider.send({ roomId: chatId, kind: "text", fields: { text: "hello" }, mode: "human-avatar", prefix: " " });

  await expect(unmarked).rejects.toBeInstanceOf(Refusal);
  expect(posted).toHaveLength(3);
});

test("a line from the owner's account beginning with a learnt mark is the agent's, tag on, after a restart too", async () => {
  whoAmI = { status: 200, id: ownerId };
  await confirmOwner(config());
  await discordProvider.send({ roomId: chatId, kind: "text", fields: { text: "hi" }, mode: "human-avatar", prefix: "🤖 agent " });
  const echoId = String(9000 + posted.length);
  handed.length = 0;

  // A line the provider did not send, read back by a store opened again on the same folder.
  const reopened = new Store(folder, async (kept) => {
    handed.push(kept.message);
  });
  const line = {
    kind: "said",
    channelId,
    guildId: "1",
    messageId: "7001",
    replyToId: null,
    authorId: ownerId,
    authorName: "owner",
    authorIsBot: false,
    text: "🤖 agent typed later",
    nonce: null,
    sentAt: 1_700_000_000_000,
    files: [],
  } as const;
  const road = {
    discord: config(),
    archive: reopened,
    service: new Service(`http://127.0.0.1:${discord.port}`, "unused"),
    account: botAccount(config()),
  };

  await handleDiscordMessage(road, { ...line, messageId: echoId, text: "🤖 agent hi", files: [] });
  await handleDiscordMessage(road, { ...line, files: [] });
  await handleDiscordMessage(road, { ...line, messageId: "7002", text: "the owner's own", files: [] });
  reopened.close();

  const identity = await store.providerNumbers().knownSenderId(discordKey, botId);

  const owner = await store.providerNumbers().knownSenderId(discordKey, ownerId);

  expect(handed.map((one) => [one.senderId, one.mode, one.text])).toEqual([
    [identity, "human-avatar", "🤖 agent hi"],
    [identity, "human-avatar", "🤖 agent typed later"],
    [owner, "bot-account", "the owner's own"],
  ]);
});
