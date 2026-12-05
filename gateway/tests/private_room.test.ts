// A person's private room against a stand-in Discord (docs/api.md, 「Private rooms」): the owner's is the channel
// the settings name, private to him before a line in it is heard; anyone else's is the DM the store wrote down
// as theirs, private to them; and a person with none has none, with no conversation opened to answer.

import { afterAll, beforeAll, expect, test } from "bun:test";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { botAccount, discordConfig } from "../src/config";
import { holdChatMachine } from "../src/machine";
import { discordKey, discordProvider, handleDiscordMessage } from "../src/provider";
import { Service } from "../src/seam";
import { Store } from "../src/store";

import type { DiscordConfig } from "../src/config";
import type { DiscordRoad } from "../src/provider";

const botId = "2002";
const botToken = `${btoa(botId)}.example.bot`;
const ownerId = "1001";
const ownerChannel = "710";
// Channels no other file of the run uses, since a run asks the platform about a channel once.
const directChannel = "610";
const person = "3003";
const stranger = "4004";

const users: Record<string, Record<string, unknown>> = {
  [botId]: { id: botId, username: "agent-bot", global_name: null },
  [ownerId]: { id: ownerId, username: "owner", global_name: null },
  [person]: { id: person, username: "person", global_name: "Person" },
};

// Every call the stand-in Discord was made, by method and path.
const asked: string[] = [];

const discord = Bun.serve({
  hostname: "127.0.0.1",
  port: 0,
  fetch(request) {
    const path = new URL(request.url).pathname;

    asked.push(`${request.method} ${path}`);

    if (path === "/users/@me") {
      return Response.json(users[botId]);
    }

    if (path === `/channels/${directChannel}`) {
      return Response.json({ id: directChannel, type: 1, recipients: [users[person]] });
    }

    if (path === `/channels/${ownerChannel}`) {
      return Response.json({ id: ownerChannel, type: 1, recipients: [users[ownerId]] });
    }

    return new Response("no route", { status: 404 });
  },
});

// The stand-in service takes every hand-over as new.
const service = Bun.serve({
  hostname: "127.0.0.1",
  port: 0,
  async fetch(request) {
    return Response.json(await request.json(), { status: 201 });
  },
});

const folder = mkdtempSync(join(tmpdir(), "discord-private-room-"));
const store = new Store(folder, async () => {});

function config(): DiscordConfig {
  const read = discordConfig();

  if (read === null) {
    throw new Error("the test's environment sets the bot token");
  }

  return read;
}

function road(): DiscordRoad {
  return {
    discord: config(),
    archive: store,
    service: new Service(`http://127.0.0.1:${service.port}`, "example-route-token"),
    account: botAccount(config()),
  };
}

async function numberOf(userId: string): Promise<number> {
  return store.providerNumbers().providerSenderId(discordKey, userId);
}

async function roomOf(channelId: string): Promise<number> {
  return store.providerNumbers().providerChatId(discordKey, channelId, "");
}

beforeAll(() => {
  Object.assign(process.env, {
    BMO_DISCORD_API_URL: `http://127.0.0.1:${discord.port}`,
    BMO_DISCORD_TOKEN: botToken,
    BMO_DISCORD_SENDER_NAME: "tester",
    BMO_DISCORD_OWNER_ID: ownerId,
    BMO_DISCORD_OWNER_CHANNEL: ownerChannel,
  });
  delete process.env.BMO_DISCORD_OWNER_TOKEN;
  holdChatMachine({ archive: store });
});

afterAll(() => {
  delete process.env.BMO_DISCORD_OWNER_ID;
  delete process.env.BMO_DISCORD_OWNER_CHANNEL;
  void discord.stop(true);
  void service.stop(true);
  store.close();
  rmSync(folder, { recursive: true, force: true });
});

test("the owner's private room is the channel the settings name, private to him before a line is heard", async () => {
  const room = await roomOf(ownerChannel);
  const owner = await numberOf(ownerId);

  expect(await discordProvider.privateRoom(owner)).toBe(room);
  expect((await discordProvider.room(room))?.privateTo).toBe(owner);
});

test("a person's private room is the DM the store wrote down as theirs, and the room says it is", async () => {
  await handleDiscordMessage(road(), {
    kind: "said",
    channelId: directChannel,
    guildId: null,
    messageId: "9001",
    replyToId: null,
    authorId: person,
    authorName: "Person",
    authorIsBot: false,
    text: "hello",
    nonce: null,
    sentAt: 1_700_000_000_000,
    files: [],
  });
  const room = await roomOf(directChannel);
  const someone = await numberOf(person);

  expect(await discordProvider.privateRoom(someone)).toBe(room);
  expect((await discordProvider.room(room))?.privateTo).toBe(someone);
});

test("a person with no DM held has no private room, and no conversation is opened for one", async () => {
  expect(await discordProvider.privateRoom(await numberOf(stranger))).toBeNull();
  expect(asked.filter((call) => call.startsWith("POST /users/@me/channels"))).toEqual([]);
});
