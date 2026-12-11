// The person road's numbers against a stand-in Discord (docs/people.md, 「Numbers」, 「What comes back down the
// socket」): a person's own one-to-one numbered once under the native id `person:<account>:<channel>` and
// answered as a one-to-one private to the person its other party is numbered as, in the person's voices alone
// and with the title it was given, nothing of it asked of Discord; the same channel under the same account
// answered as the same room, and under another account as a room of its own; the channel behind a room's number,
// whose road's room it is, and the platform's own id of a message number; an account never numbered given its
// number and a number read back to its account; a line the road sent through an account, and a marked line of
// that account's the store holds no record of, handed over as the agent's under the room's identity, while the
// same words by an account the road does not speak through, and its own unmarked words, stay that author's own;
// and the send route refusing a room of that shape whoever the voice; and a guild channel's line read through a
// person's account handed over in the channel's own room where the bot account does not read it, and left to the
// bot's socket where it does.

import { afterAll, beforeAll, expect, test } from "bun:test";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { botGuilds } from "../src/bot_guilds";
import { Refusal } from "../src/chat";
import { botAccount, discordConfig } from "../src/config";
import { holdChatMachine } from "../src/machine";
import { discordKey, discordProvider, handleDiscordMessage } from "../src/provider";
import { Service } from "../src/seam";
import { Store } from "../src/store";

import type { DiscordConfig } from "../src/config";
import type { DiscordMessage } from "../src/events";
import type { DiscordRoad } from "../src/provider";
import type { ChatVoice, HandedMessage } from "../src/chat";

const botId = "2002";
const botToken = `${btoa(botId)}.example.bot`;
const routeToken = "example-route-token";
const guildId = "777";
// A guild channel the bot account's socket reads, and the channel of person-a's own one-to-one.
const guildChannel = "555";
const ownChannel = "600";
// Person-a's own Discord account, the contact their one-to-one is with, and a stranger on no road.
const personAccount = "7007";
const contactAccount = "8008";
const strangerAccount = "9009";
// A person number no account can hold: past the range the store gives out (policy/discord.toml).
const unheldNumber = 8_999_999_999_999;

// Every message the stand-in was told to post, every channel it was asked about, and every message handed over:
// the provider's own lines through the store's callback, the rest through the stand-in service.
const posted: Record<string, unknown>[] = [];
const askedAbout: string[] = [];
// Every channel the stand-in Discord was asked about, whether it shows it or not.
const looked: string[] = [];
const handed: HandedMessage[] = [];
// The path and query of every hand-over the stand-in service took.
const handedPaths: string[] = [];

const discord = Bun.serve({
  hostname: "127.0.0.1",
  port: 0,
  async fetch(request) {
    const path = new URL(request.url).pathname;

    if (request.method === "GET" && path.startsWith("/channels/")) {
      looked.push(path);
    }

    if (request.method === "GET" && path === `/channels/${guildChannel}`) {
      askedAbout.push(guildChannel);

      return Response.json({ id: guildChannel, name: "general" });
    }

    if (request.method === "GET" && path === `/channels/${ownChannel}`) {
      askedAbout.push(ownChannel);

      return Response.json({ id: ownChannel, name: "asked of Discord" });
    }

    if (request.method === "POST" && path === `/channels/${guildChannel}/messages`) {
      posted.push(await request.json() as Record<string, unknown>);

      return Response.json({ id: "9501" });
    }

    if (request.method === "PUT" && path.startsWith("/rooms/")) {
      handedPaths.push(path + new URL(request.url).search);
      handed.push(await request.json() as HandedMessage);

      return Response.json({});
    }

    return new Response("no route", { status: 404 });
  },
});

const folder = mkdtempSync(join(tmpdir(), "discord-people-"));
const store = new Store(folder, async (kept) => {
  handed.push(kept.message);
});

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
    service: new Service(`http://127.0.0.1:${discord.port}`, routeToken),
    account: botAccount(config()),
  };
}

let sent = 0;

// A line the bot account's socket delivers in the guild channel, written by `authorId`.
async function delivered(authorId: string, messageId: string, text: string): Promise<void> {
  sent += 1;

  const message: DiscordMessage = {
    kind: "said",
    channelId: guildChannel,
    guildId,
    messageId,
    replyToId: null,
    authorId,
    authorName: authorId,
    authorIsBot: authorId === botId,
    text,
    sentAt: 1_700_000_000_000 + sent,
    files: [],
  };

  await handleDiscordMessage(road(), message);
}

async function roomOf(native: string): Promise<number | null> {
  return store.providerNumbers().knownChatId(discordKey, native);
}

// The number a native room id holds, where the store has numbered it.
async function heldRoom(native: string): Promise<number> {
  const number = await roomOf(native);

  if (number === null) {
    throw new Error(`${native} holds no room number`);
  }

  return number;
}

async function numberOf(userId: string): Promise<number> {
  const number = await store.providerNumbers().knownSenderId(discordKey, userId);

  if (number === null) {
    throw new Error(`${userId} holds no number`);
  }

  return number;
}

let ownRoom = 0;
let guildRoom = 0;

beforeAll(async () => {
  Object.assign(process.env, {
    BMO_DISCORD_API_URL: `http://127.0.0.1:${discord.port}`,
    BMO_DISCORD_TOKEN: botToken,
    BMO_DISCORD_SENDER_NAME: "tester",
  });
  holdChatMachine({ archive: store });
  guildRoom = await store.providerNumbers().providerChatId(discordKey, guildChannel, "general");
});

afterAll(() => {
  void discord.stop(true);
  store.close();
  rmSync(folder, { recursive: true, force: true });
});

test("a person's own one-to-one is numbered under its native id and answered as a room of its own", async () => {
  const asked = await discordProvider.personRooms(Number(personAccount), [
    { channel: ownChannel, user: contactAccount, title: "Contact", guild: null },
  ]);

  expect(asked.rooms).toHaveLength(1);

  const room = asked.rooms[0];
  const contact = await numberOf(contactAccount);

  if (room === undefined) {
    throw new Error("the room named went unanswered");
  }

  ownRoom = room.roomId;
  // The number is the one this provider gives the native id the one-to-one is named by, and the person it is
  // private to is the number its other party is filed under.
  expect(room.channel).toBe(ownChannel);
  expect(room.roomId).toBe(await heldRoom(`person:${personAccount}:${ownChannel}`));
  expect(room.privateTo).toBe(contact);
  expect(await store.chats().personRoom(discordKey, room.roomId)).toEqual({
    account: personAccount,
    senderId: contact,
    title: "Contact",
  });
  expect(await store.chats().personRoomsOf(discordKey, personAccount)).toEqual([
    { chatId: room.roomId, senderId: contact, title: "Contact" },
  ]);
  expect(await store.chats().personRoomOf(discordKey, personAccount, contact)).toBe(room.roomId);
  // The road's two voices and none of the bot's, and no identity: the bot account is not in the channel. What
  // the room is comes from what the store holds, asked of nobody.
  expect(await discordProvider.room(room.roomId)).toEqual({
    id: room.roomId,
    owns: true,
    identity: null,
    privateTo: room.privateTo,
    title: "Contact",
    modes: ["human-reader", "human-avatar"],
  });
  expect(askedAbout).toEqual([]);
  // The channel itself is answered, never an id of this repository's making.
  expect(await discordProvider.roomChannel(room.roomId)).toEqual({
    channelId: ownChannel,
    personAccount: Number(personAccount),
    messageId: null,
  });
});

test("the same channel under the same account is the same room, and under another account a room of its own", async () => {
  const again = await discordProvider.personRooms(Number(personAccount), [
    { channel: ownChannel, user: contactAccount, title: "", guild: null },
  ]);
  const other = await discordProvider.personRooms(Number(strangerAccount), [
    { channel: ownChannel, user: contactAccount, title: "Contact", guild: null },
  ]);

  expect(again.rooms).toEqual([{ channel: ownChannel, roomId: ownRoom, privateTo: await numberOf(contactAccount), botReads: false }]);
  // A title named by nothing leaves the one that stands.
  expect((await discordProvider.room(ownRoom))?.title).toBe("Contact");
  expect(other.rooms[0]?.roomId).not.toBe(ownRoom);
  expect(await discordProvider.roomChannel(other.rooms[0]?.roomId ?? 0)).toEqual({
    channelId: ownChannel,
    personAccount: Number(strangerAccount),
    messageId: null,
  });
});

test("a guild room the socket reads is nobody's own, and its message numbers answer with the platform's ids", async () => {
  const marked = await discordProvider.personSend({
    roomId: guildRoom,
    message: "6101",
    voice: "human-avatar",
    account: personAccount,
    prefix: "[agent] ",
  });

  expect(marked.messageId).toBe(await store.messages().messageIdOf(discordKey, guildRoom, "6101"));
  expect(await discordProvider.roomChannel(guildRoom, marked.messageId)).toEqual({
    channelId: guildChannel,
    personAccount: null,
    messageId: "6101",
  });
  expect(await discordProvider.roomChannel(guildRoom, unheldNumber)).toEqual({
    channelId: guildChannel,
    personAccount: null,
    messageId: null,
  });
  expect(await discordProvider.roomChannel(guildRoom)).toEqual({
    channelId: guildChannel,
    personAccount: null,
    messageId: null,
  });
  expect(await discordProvider.roomChannel(-1)).toBeNull();
  expect((await discordProvider.room(guildRoom))?.modes).toEqual(["bot-account"]);
});

test("a Discord account never numbered is given its number, and a number is read back to its account", async () => {
  const asked = await discordProvider.people([strangerAccount, personAccount, contactAccount], [await numberOf(contactAccount)]);
  const stranger = await numberOf(strangerAccount);

  expect(asked.people).toEqual([
    { user: strangerAccount, number: stranger },
    { user: personAccount, number: await numberOf(personAccount) },
    { user: contactAccount, number: await numberOf(contactAccount) },
  ]);
  // An account named twice is answered once, a number named that an account named also holds adds nothing,
  // and a number no account holds names nobody.
  expect(await discordProvider.people([strangerAccount, strangerAccount], [stranger, stranger])).toEqual({
    people: [{ user: strangerAccount, number: stranger }],
  });
  expect(await discordProvider.people([], [stranger, unheldNumber])).toEqual({
    people: [{ user: strangerAccount, number: stranger }],
  });
});

test("an agent's line by an account the road speaks through is the agent's, and another account's words stay its own", async () => {
  const marked = await discordProvider.personSend({
    roomId: guildRoom,
    message: "6102",
    voice: "human-avatar",
    account: personAccount,
    prefix: "[agent] ",
  });

  expect(marked.messageId).toBe(await store.messages().messageIdOf(discordKey, guildRoom, "6102"));
  expect(await store.chats().personAccount(discordKey, personAccount)).toBe(true);
  expect(await store.chats().personAccount(discordKey, strangerAccount)).toBe(false);
  handed.length = 0;

  // The line the road sent coming back down the bot account's socket, the same mark with no record behind it,
  // the same words from an account the road does not speak through, and person-a typing their own words.
  await delivered(personAccount, "6102", "[agent] hello");
  await delivered(personAccount, "6103", "[agent] typed by hand");
  await delivered(strangerAccount, "6104", "[agent] hello");
  await delivered(personAccount, "6105", "person-a's own words");

  const identity = await numberOf(botId);

  expect(handed.map((one) => [one.senderId, one.senderName, one.mode, one.text])).toEqual([
    [identity, "tester", "human-avatar", "[agent] hello"],
    [identity, "tester", "human-avatar", "[agent] typed by hand"],
    [await numberOf(strangerAccount), strangerAccount, "bot-account", "[agent] hello"],
    [await numberOf(personAccount), personAccount, "bot-account", "person-a's own words"],
  ]);
  // The agent's own lines are kept and never routed, so they carry no room with them; what is handed over as a
  // person's own words travels with the room as the provider knows it.
  expect(handed.map((one) => Object.keys(one.room).length)).toEqual([0, 0, 2, 2]);
  expect(handed[3]?.room).toEqual({ identity, privateTo: null });
  // The marked line the store held no record of is written down as the agent's, and the mark is learnt into the
  // data folder, so both are known after a restart too.
  expect(await store.messages().personSendVoice(discordKey, guildRoom, "6103")).toBe("human-avatar");
  const reopened = new Store(folder, async () => {});
  expect(reopened.avatarMarks().leading("[agent] typed after a restart")).toBe("[agent]");
  reopened.close();
  expect(posted).toEqual([]);
  // A send Discord answered with no message leaves nothing numbered.
  expect(await discordProvider.personSend({
    roomId: ownRoom,
    message: null,
    voice: "human-reader",
    account: personAccount,
    prefix: null,
  })).toEqual({ messageId: null });
});

test("the send route refuses a person's own one-to-one whoever the voice", async () => {
  const voices: ChatVoice[] = ["bot-account", "human-reader", "human-avatar"];

  for (const mode of voices) {
    const refused = await discordProvider
      .send({ roomId: ownRoom, kind: "text", fields: { text: "hello" }, mode, prefix: "[agent] " })
      .catch((why: unknown) => why);

    expect(refused).toBeInstanceOf(Refusal);
    expect((refused as Refusal).code).toBe("platform");
    expect((refused as Refusal).detail).toContain("a person's own one-to-one");
  }

  // Nothing at all was asked of Discord for the three voices.
  expect(posted).toEqual([]);
  // A room the bot account is in is still sent into.
  expect(await discordProvider.send({ roomId: guildRoom, kind: "text", fields: { text: "hello" }, mode: "bot-account" }))
    .toEqual({ messageId: await store.messages().messageIdOf(discordKey, guildRoom, "9501"), missed: [] });
  expect(posted).toEqual([{ content: "hello" }]);
});

test("a line read through a person's own account is handed over naming the account, once, and the road's own line is kept", async () => {
  const account = 42;
  const channel = "610";
  const service = new Service(`http://127.0.0.1:${discord.port}`, routeToken);
  const line = (id: string, author: string, text: string) => ({
    name: `0001-${id}.json`,
    kind: "created" as const,
    message: { id, channel_id: channel, content: text, timestamp: "2026-01-02T03:04:05.000Z", author: { id: author, global_name: author === contactAccount ? "Contact" : "Me" } },
    account: personAccount,
    recipients: [{ id: contactAccount, global_name: "Contact" }],
    title: null,
  });
  handed.length = 0;
  handedPaths.length = 0;

  expect(await discordProvider.personHeard({ account, line: line("7001", contactAccount, "hello from a friend") }, service)).toEqual({ handed: true });
  // The same line read again after the resident reconnected is handed once.
  expect(await discordProvider.personHeard({ account, line: line("7001", contactAccount, "hello from a friend") }, service)).toEqual({ handed: false });

  const room = await heldRoom(`person:${account}:${channel}`);

  expect(handedPaths).toEqual([`/rooms/${room}/messages/1?accountId=${account}`]);
  expect(handed[0]?.text).toBe("hello from a friend");
  expect(handed[0]?.senderId).toBe(await numberOf(contactAccount));
  expect(handed[0]?.mode).toBe("human-reader");
  expect(handed[0]?.room).toEqual({ identity: await numberOf(personAccount), privateTo: await numberOf(contactAccount) });
  expect(await store.chats().personAccount(discordKey, personAccount)).toBe(true);

  // A line the road sent through the account comes back down its socket and is kept, not handed.
  await discordProvider.personSend({ roomId: room, message: "7002", voice: "human-reader", account: personAccount, prefix: null });
  expect(await discordProvider.personHeard({ account, line: line("7002", personAccount, "sent by the road") }, service)).toEqual({ handed: false });
  // The person typing in their own app is their own line, handed over like any other.
  expect(await discordProvider.personHeard({ account, line: line("7003", personAccount, "typed by hand") }, service)).toEqual({ handed: true });
  expect(handed.map((one) => one.text)).toEqual(["hello from a friend", "typed by hand"]);
});

test("a one-to-one line with no party but the account is dropped with its channel named, never titled by a stand-in", async () => {
  const account = 42;
  const channel = "611";
  const service = new Service(`http://127.0.0.1:${discord.port}`, routeToken);
  const line = {
    name: "0005-7401.json",
    kind: "created" as const,
    message: { id: "7401", channel_id: channel, content: "alone", timestamp: "2026-01-02T03:04:05.000Z", author: { id: personAccount, global_name: "Me" } },
    account: personAccount,
    recipients: [{ id: personAccount, global_name: "Me" }],
    title: null,
  };
  const logged: string[] = [];
  const error = console.error;
  handed.length = 0;
  console.error = (...what: unknown[]) => {
    logged.push(what.join(" "));
  };

  try {
    expect(await discordProvider.personHeard({ account, line }, service)).toEqual({ handed: false });
  } finally {
    console.error = error;
  }

  expect(handed).toEqual([]);
  expect(logged).toHaveLength(1);
  expect(logged[0]).toContain(`channel ${channel}`);
});

test("a guild channel's line read through a person's account is handed over where the bot does not read the channel", async () => {
  const account = 42;
  // A channel the stand-in Discord does not show the bot account.
  const hidden = "620";
  const service = new Service(`http://127.0.0.1:${discord.port}`, routeToken);
  const line = (id: string, channel: string, author: string, title: string | null) => ({
    name: `0002-${id}.json`,
    kind: "created" as const,
    message: { id, channel_id: channel, guild_id: "888", content: `line ${id}`, timestamp: "2026-01-02T03:04:05.000Z", author: { id: author, username: "tester" } },
    account: personAccount,
    recipients: [],
    title,
  });
  handed.length = 0;
  handedPaths.length = 0;

  expect(await discordProvider.personHeard({ account, line: line("7101", hidden, strangerAccount, "quiet") }, service)).toEqual({ handed: true });
  // A channel the bot account reads is its socket's: the line read through the person's account is left.
  expect(await discordProvider.personHeard({ account, line: line("7102", guildChannel, strangerAccount, "general") }, service)).toEqual({ handed: false });

  // The channel's own room, the one the bot account's socket would number it under.
  const room = await heldRoom(hidden);

  expect(handedPaths).toEqual([`/rooms/${room}/messages/1?accountId=${account}`]);
  expect(handed[0]?.text).toBe("line 7101");
  expect(handed[0]?.senderId).toBe(await numberOf(strangerAccount));
  expect(handed[0]?.room).toEqual({ identity: await numberOf(personAccount), privateTo: null });
  expect(await discordProvider.room(room)).toEqual({
    id: room,
    owns: true,
    identity: null,
    privateTo: null,
    title: "quiet",
    modes: ["human-reader", "human-avatar"],
  });
  expect(await discordProvider.roomChannel(room)).toEqual({ channelId: hidden, personAccount: null, messageId: null });

  // The bot account is not in the channel, so no send of this gateway goes into it.
  const refused = await discordProvider
    .send({ roomId: room, kind: "text", fields: { text: "hello" }, mode: "bot-account" })
    .catch((why: unknown) => why);

  expect(refused).toBeInstanceOf(Refusal);
  expect((refused as Refusal).detail).toContain("the bot account is not in");

  // A person's room listing numbers each channel under its own id and says which the bot reads.
  const listed = await discordProvider.personRooms(account, [
    { channel: hidden, user: "", title: "quiet", guild: "888" },
    { channel: guildChannel, user: "", title: "general", guild: guildId },
  ]);

  expect(listed.rooms).toEqual([
    { channel: hidden, roomId: room, privateTo: null, botReads: false },
    { channel: guildChannel, roomId: guildRoom, privateTo: null, botReads: true },
  ]);
});

test("a guild the bot account's socket says it is not in settles a channel's reading with no call to Discord", async () => {
  const account = 42;
  const quiet = "621";
  const service = new Service(`http://127.0.0.1:${discord.port}`, routeToken);
  const line = (id: string, channel: string, guild: string) => ({
    name: `0003-${id}.json`,
    kind: "created" as const,
    message: { id, channel_id: channel, guild_id: guild, content: `line ${id}`, timestamp: "2026-01-02T03:04:05.000Z", author: { id: strangerAccount, username: "tester" } },
    account: personAccount,
    recipients: [],
    title: "elsewhere",
  });
  looked.length = 0;

  try {
    botGuilds.started([guildId]);

    expect(await discordProvider.personHeard({ account, line: line("7201", quiet, "889") }, service)).toEqual({ handed: true });
    expect(looked).toEqual([]);

    // A guild the bot account left: even a channel it was shown before is read through the person's account.
    botGuilds.left(guildId);
    expect(await discordProvider.personHeard({ account, line: line("7202", guildChannel, guildId) }, service)).toEqual({ handed: true });
    expect(looked).toEqual([]);
  } finally {
    botGuilds.ended();
  }
});


test("a guild channel's line two people's accounts both read is handed over once", async () => {
  const shared = "622";
  const service = new Service(`http://127.0.0.1:${discord.port}`, routeToken);
  const line = (reader: string) => ({
    name: "0004-7301.json",
    kind: "created" as const,
    message: { id: "7301", channel_id: shared, guild_id: "890", content: "line 7301", timestamp: "2026-01-02T03:04:05.000Z", author: { id: strangerAccount, username: "tester" } },
    account: reader,
    recipients: [],
    title: "shared",
  });
  handedPaths.length = 0;

  expect(await discordProvider.personHeard({ account: 42, line: line(personAccount) }, service)).toEqual({ handed: true });
  expect(await discordProvider.personHeard({ account: 43, line: line(contactAccount) }, service)).toEqual({ handed: false });
  expect(handedPaths).toEqual([`/rooms/${await heldRoom(shared)}/messages/1?accountId=42`]);
});

test("a group conversation read through a person's account is their own room, private to nobody and titled by it", async () => {
  const account = 42;
  const group = "630";
  const service = new Service(`http://127.0.0.1:${discord.port}`, routeToken);
  handed.length = 0;
  handedPaths.length = 0;

  expect(await discordProvider.personHeard({
    account,
    line: {
      name: "0005-7401.json",
      kind: "created",
      message: { id: "7401", channel_id: group, content: "who is coming", timestamp: "2026-01-02T03:04:05.000Z", author: { id: contactAccount, username: "tester" } },
      account: personAccount,
      recipients: [{ id: contactAccount, username: "tester" }, { id: strangerAccount, username: "other" }],
      title: "Trip",
    },
  }, service)).toEqual({ handed: true });

  const room = await heldRoom(`person:${account}:${group}`);

  expect(handedPaths).toEqual([`/rooms/${room}/messages/1?accountId=${account}`]);
  expect(handed[0]?.room).toEqual({ identity: await numberOf(personAccount), privateTo: null });
  expect((await discordProvider.room(room))?.title).toBe("Trip");

  const listed = await discordProvider.personRooms(account, [{ channel: group, user: "", title: "Trip", guild: null }]);

  expect(listed.rooms).toEqual([{ channel: group, roomId: room, privateTo: null, botReads: false }]);
});
