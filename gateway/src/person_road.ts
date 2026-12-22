// The person road's side of the gateway (docs/people.md): the numbers of the rooms, people and messages a
// person's own account reads and sends, the lines it reads handed over, and the rooms only its voices speak in.

import { chatMachine } from "./machine";
import { botGuilds } from "./bot_guilds";
import { discordPolicy } from "./settings";
import { channelOf } from "./api";
import { discordConfig } from "./config";
import { parseDispatch } from "./events";
import { notReady } from "./chat";
import { hand, keptOf, personSendOf } from "./hand_over";

import type { KeptMessage, Store } from "./store";
import type { Service } from "./seam";
import type { DiscordMessage } from "./events";
import type { ProviderRoom } from "./chat";

// The mark a room's native id carries where it is one person's own one-to-one.
const personMark = discordPolicy.people.mark;

export async function roomOf(chatId: number): Promise<string | null> {
  return await chatMachine()?.archive.providerNumbers().providerRoom(chatId) ?? null;
}

// The native id a person's own one-to-one is numbered under: the policy's mark, the account, a colon, then the
// channel (docs/people.md, 「Numbers」).
function personNativeId(account: string, channel: string): string {
  return `${personMark}${account}:${channel}`;
}

// The account and the channel a native id names where it is one person's own one-to-one, or null where it is a
// room the bot account's socket reads. Only an account written as a number is one the road speaks through.
function personPartsOf(native: string): { account: string; channel: string } | null {
  if (!native.startsWith(personMark)) {
    return null;
  }

  const written = native.slice(personMark.length);
  const split = written.indexOf(":");
  const account = split === -1 ? "" : written.slice(0, split);

  return /^\d+$/.test(account) ? { account, channel: written.slice(account.length + 1) } : null;
}

// What a room's number stands for on Discord (docs/api.md, 「A person's account」): the channel it is, whose
// person road's own one-to-one it is where it is one, and the platform's own id of the message number the call
// named, where the store holds one.
export interface RoomChannel {
  channelId: string;
  personAccount: number | null;
  messageId: string | null;
}

// One Discord account and the number this provider gives the person it is.
export interface PersonNumber {
  user: string;
  number: number;
}

// One room of a person's own account: a one-to-one, named by its channel, the account it is with and the name
// its room is titled by; or a guild's channel, named by its channel, its guild and its name, the account empty.
export interface PersonRoomAsk {
  channel: string;
  user: string;
  title: string;
  guild: string | null;
}

// One room of a person's own account as the store numbers it, the person a one-to-one is private to, and
// whether the bot account reads a guild channel itself.
export interface PersonRoomHeld {
  channel: string;
  roomId: number;
  privateTo: number | null;
  botReads: boolean;
}

// A line that went out through a person's own Discord account: the room it went into, the message Discord made,
// the voice it went in, the account it went out in, and the mark an agent's line went behind.
export interface PersonSend {
  roomId: number;
  message: string | null;
  voice: string;
  account: string;
  prefix: string | null;
}

// One line the resident on a person's node read on the account's socket, as the service passes it on: whether it
// was said or changed, the message as Discord's socket gave it, the account the resident reads as, the people a
// one-to-one is with, and a guild channel's name (docs/people.md, 「Reading」).
export interface HeardLine {
  name: string;
  kind: "created" | "edited";
  message: Record<string, unknown>;
  account: string;
  recipients: Record<string, unknown>[];
  title: string | null;
}

// A line read through a person's own account: the account number the receiving side knows it by, and the line.
export interface PersonHeard {
  account: number;
  line: HeardLine;
}

// The name a Discord user goes by, as a channel's recipient carries it.
function userName(user: Record<string, unknown> | undefined): string {
  if (typeof user?.global_name === "string" && user.global_name !== "") {
    return user.global_name;
  }

  return typeof user?.username === "string" ? user.username : "";
}

// The store the person road's calls number in, or the not-ready refusal before there is one.
function readyArchive(): Store {
  const machine = chatMachine();

  if (machine === null) {
    throw notReady();
  }

  return machine.archive;
}

// How long the answer to whether the bot account sees a channel is kept before Discord is asked again.
const sightKeptMs = 10 * 60 * 1000;
const botSight = new Map<string, { sees: boolean; at: number }>();

// Whether the bot account reads a guild channel itself. A guild its socket says it is not in settles it with no
// call; a channel of a guild it is in, or of one not known yet, is the bot's where Discord shows it the channel.
// A channel the bot reads is its socket's, and a person's account reads only the rest (docs/people.md,
// 「Reading」). With no bot account, it reads none.
async function botReads(channelId: string, guildId: string | null): Promise<boolean> {
  const discord = discordConfig();

  if (discord === null) {
    return false;
  }

  if (guildId !== null && botGuilds.holds(guildId) === false) {
    return false;
  }

  const kept = botSight.get(channelId);

  if (kept !== undefined && Date.now() - kept.at < sightKeptMs) {
    return kept.sees;
  }

  let sees: boolean;

  try {
    await channelOf(discord, channelId);
    sees = true;
  } catch {
    sees = false;
  }

  botSight.set(channelId, { sees, at: Date.now() });

  return sees;
}

// A room only a person's own voices speak in. No socket of this provider stands in it, so it has no identity,
// and its title is the one its lines carried, none where they carried none.
export function personRoomAnswer(chatId: number, privateTo: number | null, title: string): ProviderRoom {
  return {
    id: chatId,
    owns: true,
    identity: null,
    privateTo,
    title: title === "" ? null : title,
    modes: ["human-reader", "human-avatar"],
  };
}

// What a guild channel read through a person's account alone is, or null where the bot account reads it.
export async function personChannelRoomOf(archive: Store, chatId: number, channelId: string): Promise<ProviderRoom | null> {
  const marked = await archive.chats().personChannelRoom(chatId);

  if (marked === null || await botReads(channelId, await archive.chats().roomGuild(chatId))) {
    return null;
  }

  return personRoomAnswer(chatId, null, marked.title);
}

// A guild channel's line read through a person's own account: handed over in the channel's own room, the one the
// bot account's socket would number it under, unless the bot reads the channel itself.
async function personGuildHeard(
  archive: Store,
  service: Service,
  request: PersonHeard,
  message: DiscordMessage,
): Promise<{ handed: boolean }> {
  const { line } = request;
  const title = line.title ?? "";
  const chatId = await archive.providerNumbers().providerChatId(message.channelId);

  if (await botReads(message.channelId, message.guildId)) {
    return { handed: false };
  }

  if (message.guildId !== null) {
    await archive.chats().setRoomGuild(chatId, message.guildId);
  }

  await archive.chats().setPersonChannelRoom(chatId, title);

  if (line.account !== "") {
    await archive.chats().markPersonAccount(line.account);
  }

  const identity = line.account === "" ? null : await archive.providerNumbers().providerSenderId(line.account);

  return await handPersonLine(archive, service, request, message, chatId, { identity, privateTo: null });
}

// A line read through a person's own account kept and handed over in its room, naming the account. A line the
// road sent through the account is kept and not handed, and a line handed before is handed once.
async function handPersonLine(
  archive: Store,
  service: Service,
  request: PersonHeard,
  message: DiscordMessage,
  chatId: number,
  room: KeptMessage["message"]["room"],
): Promise<{ handed: boolean }> {
  const { line } = request;
  const fromAccount = message.authorId !== "" && message.authorId === line.account;
  const sentVoice = fromAccount ? await personSendOf(archive, chatId, message) : null;
  const writerId = message.authorId === "" ? null : await archive.providerNumbers().providerSenderId(message.authorId);
  const kept = await keptOf(archive, chatId, message, {
    senderId: writerId,
    senderName: message.authorName,
    mode: sentVoice ?? "human-reader",
    room,
  });

  // The road's own line comes back down the account's socket. Its send numbered it and the receiving side
  // holds it from the send's answer, so it is neither kept again nor answered.
  if (sentVoice !== null) {
    return { handed: false };
  }

  if (message.kind === "edited") {
    await service.handOver(kept.chatId, kept.messageId, kept.message, request.account);

    return { handed: true };
  }

  return { handed: await hand(archive, service, kept, request.account) };
}

// The channel a room's number stands for, whose person road's own one-to-one it is where it is one, and the
// platform's own id of the message number the call named, where the store holds one. Null where the number is
// none of this provider's rooms. Nothing of it is asked of Discord (docs/api.md, 「A person's account」).
export async function roomChannel(chatId: number, messageId: number | null = null): Promise<RoomChannel | null> {
  const native = await roomOf(chatId);

  if (native === null) {
    return null;
  }

  const machine = chatMachine();
  const held = messageId === null || machine === null
    ? null
    : await machine.archive.messages().nativeMessageId(chatId, messageId);
  const person = personPartsOf(native);

  return person === null
    ? { channelId: native, personAccount: null, messageId: held }
    : { channelId: person.channel, personAccount: Number(person.account), messageId: held };
}

// The number of each Discord account named, given on first sight as the socket gives one, and the account
// behind each number named. A number no account holds names nobody and is left out of the answer.
export async function people(users: string[], numbers: number[]): Promise<{ people: PersonNumber[] }> {
  const archive = readyArchive();
  const pairs = new Map<string, number>();

  for (const user of users) {
    if (!pairs.has(user)) {
      pairs.set(user, await archive.providerNumbers().providerSenderId(user));
    }
  }

  for (const number of numbers) {
    const user = await archive.providerNumbers().personNative(number);

    if (user !== null && !pairs.has(user)) {
      pairs.set(user, number);
    }
  }

  return { people: [...pairs].map(([user, number]) => ({ user, number })) };
}

// A person's own one-to-ones numbered under the native id each is known by, each beside the person it is
// private to and titled by the name newly named; a guild's channel numbered under its own id, as the bot
// account's socket numbers it, and marked as read through people's accounts where the bot does not read it.
// A channel already numbered keeps its number (docs/people.md, 「Numbers」).
export async function personRooms(account: number, rooms: PersonRoomAsk[]): Promise<{ rooms: PersonRoomHeld[] }> {
  const archive = readyArchive();
  const spoken = String(account);
  const held: PersonRoomHeld[] = [];

  for (const room of rooms) {
    if (room.guild !== null) {
      const roomId = await archive.providerNumbers().providerChatId(room.channel);
      const reads = await botReads(room.channel, room.guild);

      await archive.chats().setRoomGuild(roomId, room.guild);

      if (!reads) {
        await archive.chats().setPersonChannelRoom(roomId, room.title);
      }

      held.push({ channel: room.channel, roomId, privateTo: null, botReads: reads });
      continue;
    }

    // A one-to-one names the person it is with; a group conversation names nobody and is private to nobody.
    const privateTo = room.user === "" ? null : await archive.providerNumbers().providerSenderId(room.user);
    const roomId = await archive.providerNumbers().providerChatId(personNativeId(spoken, room.channel));

    await archive.chats().setPersonRoom(roomId, spoken, privateTo, room.title);
    held.push({ channel: room.channel, roomId, privateTo, botReads: false });
  }

  return { rooms: held };
}

// A line read through a person's own account: a one-to-one's or a group conversation's numbered under the native
// id the road knows it by, beside the person a one-to-one is private to, and a guild channel's under the channel's own id; its writer and its
// message numbered, and the line handed over naming the account (docs/people.md, 「Reading」).
export async function personHeard(request: PersonHeard, service: Service): Promise<{ handed: boolean }> {
  const archive = readyArchive();
  const { line } = request;
  const message = parseDispatch({ op: 0, t: line.kind === "edited" ? "MESSAGE_UPDATE" : "MESSAGE_CREATE", d: line.message });

  if (message === null) {
    return { handed: false };
  }

  if (message.guildId !== null) {
    return await personGuildHeard(archive, service, request, message);
  }

  // A group conversation's line carries its title and is private to nobody; a one-to-one's is private to the
  // other party and titled by their name.
  const spoken = String(request.account);
  const other = line.recipients.find((user) => typeof user.id === "string" && user.id !== line.account);

  if (line.title === null && other === undefined) {
    console.error(`discord: dropped a line in channel ${message.channelId}: a one-to-one with no party but the account`);

    return { handed: false };
  }

  const otherId = line.title === null && typeof other?.id === "string" ? other.id : null;
  const title = line.title ?? userName(other);
  const privateTo = otherId === null ? null : await archive.providerNumbers().providerSenderId(otherId);
  const chatId = await archive.providerNumbers().providerChatId(personNativeId(spoken, message.channelId));

  await archive.chats().setPersonRoom(chatId, spoken, privateTo, title);

  if (line.account !== "") {
    await archive.chats().markPersonAccount(line.account);
  }

  const identity = line.account === "" ? null : await archive.providerNumbers().providerSenderId(line.account);

  return await handPersonLine(archive, service, request, message, chatId, { identity, privateTo });
}

// A line that went out through a person's own account: its mark learnt, the account written down as one the
// road speaks through, and the message marked as this provider's own, answered with the number it is numbered
// under.
export async function personSend(request: PersonSend): Promise<{ messageId: number | null }> {
  const archive = readyArchive();

  if (request.prefix !== null) {
    archive.avatarMarks().learn(request.prefix);
  }

  if (request.account !== "") {
    await archive.chats().markPersonAccount(request.account);
  }

  if (request.message === null) {
    return { messageId: null };
  }

  const messageId = await archive.messages().assignMessageId(request.roomId, request.message);

  await archive.messages().markPersonSend(request.roomId, request.message, request.voice);

  return { messageId };
}
