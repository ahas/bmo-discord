// The Discord chat provider's gateway side, and the fullest surface of the providers: words, an answer
// aimed at a message, a picture, a file, a sticker, a reaction, a pin, the typing state and an edit of what
// the agent itself said. The service declares the provider and runs its dialect; what stands here reads the
// rooms, performs the sends and answers the room questions, and tells the service who is typing in a room
// and who is reachable (docs/boundary-api.md, docs/discord.md 「Typing and presence」).
//
// It reads by one account, the official bot account, on one socket. The bot is delivered a room's every
// message where the application has been given the MESSAGE_CONTENT intent, which is privileged and asked
// for in the developer portal; without it the gateway refuses the connection outright and says so
// (`gateway.ts`). The owner's own account, where its token is set, sends in the `human-reader` and
// `human-avatar` voices at the provider's pace and reads nothing (docs/discord.md, 「The owner's account」).
// Every other person's own account sends through the service, which runs the call on that person's node: this
// process makes none of those calls and holds their numbers, the accounts the road speaks through and the marks
// their lines carry (docs/people.md, 「Numbers」).
//
// Ids: a channel, a person and a message are all snowflakes — 64-bit numbers above what a number
// holds exactly — so the store numbers all three itself and the platform's ids stay strings.

import { chatMachine } from "./machine";
import { botGuilds } from "./bot_guilds";
import { discordPolicy, discordWords, fillMarks, senderName } from "./settings";
import { markOf } from "./avatar";
import { channelName, channelOf, directRecipient, editMessage, pin, react, sendFile, sendImage, sendMessage, sendSticker, typing } from "./api";
import { accountFor, accountIdFromToken, botAccount, botTokenMissing, discordConfig, isOwnerVoice, voiceMissing } from "./config";
import { openGateway } from "./gateway";
import { parseDispatch } from "./events";
import { acceptBotToken, botTokenAnswer, confirmBotToken, forgetBotToken, rejectBotToken } from "./bot";
import { keepConfirming, onOwnerAccount, ownerConfirmation } from "./owner";
import { PresenceBook, keepCheckingPresence, presenceGrant, refusePresence } from "./presence";
import { Refusal, notReady, platformRefusal } from "./chat";

import type { KeptMessage, Store } from "./store";
import type { Service } from "./seam";
import type { DiscordCall } from "./api";
import type { DiscordAccount, DiscordConfig, OwnerVoice } from "./config";
import type { DiscordMessage, DiscordTyping } from "./events";
import type { DiscordSocket } from "./gateway";
import type { OwnerConfirmation } from "./owner";
import type { HeldPresence } from "./presence";
import type { ChatSendRequest, ChatSent, ChatVoice, Heard, PersonInRooms, ProviderRoom } from "./chat";

// The name this provider is known by: written onto every message it hands over, and the provider whose
// rooms, people and messages the store numbers.
export const discordKey = "discord";

// The kinds of send the provider performs, as its declaration carries them.
const can = new Set(discordPolicy.can);

// The kinds the owner's account sends: words and the typing state.
const ownerKinds = new Set(["text", "edit", "typing"]);

// The mark a room's native id carries where it is one person's own one-to-one.
const personMark = discordPolicy.people.mark;

// A send through the owner's account whose message has not yet been answered with its id: the nonce it went
// with, and its channel and words, which is how its echo is known should the socket bring it back first.
interface AwaitedEcho {
  channelId: string;
  nonce: string;
  words: string;
  voice: OwnerVoice;
}

const awaitedEchoes = new Set<AwaitedEcho>();

// When this provider last made the owner's account type in each channel: a typing start of that account there
// within a mark's life is this provider's own coming back.
const ownerTypedAt = new Map<string, number>();

// The words a send puts out in a voice: in `human-avatar` behind the prefix, followed by one space unless it
// ends in one, and left as they are where they already begin with its mark; in any other voice exactly as given.
export function wordsIn(voice: ChatVoice, words: string, prefix: string | null): string {
  if (voice !== "human-avatar" || prefix === null || words.startsWith(markOf(prefix))) {
    return words;
  }

  return /\s$/.test(prefix) ? `${prefix}${words}` : `${prefix} ${words}`;
}

// The prefix a send in a voice carries: the send's own in `human-avatar`, none in any other voice. The provider
// holds no prefix of its own, so a `human-avatar` send whose prefix is missing or blank is refused, and the
// owner's account never says the agent's words unmarked.
export function prefixFor(voice: ChatVoice, request: ChatSendRequest): string | null {
  if (voice !== "human-avatar") {
    return null;
  }

  if (request.prefix === undefined || request.prefix === null || request.prefix.trim() === "") {
    throw platformRefusal("A human-avatar send needs a prefix, and this send names none.");
  }

  return request.prefix;
}

async function roomOf(chatId: number): Promise<string | null> {
  return await chatMachine()?.archive.providerNumbers().providerRoom(discordKey, chatId) ?? null;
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

// What a message that carried a file says in the record. This provider declares no `fetchMedia`, so
// what a file leaves in the record is a mark and never a path.
function wordsOf(message: DiscordMessage): string {
  if (message.text !== "") {
    return message.text;
  }

  const file = message.files[0];

  if (file === undefined) {
    return "";
  }

  return file.contentType?.startsWith("image/") === true ? discordWords.picture_mark : fillMarks(discordWords.document_kept, { name: file.name });
}

export interface DiscordRoad {
  discord: DiscordConfig;
  archive: Store;
  service: Service;
  // The account whose socket delivered the message.
  account: DiscordAccount;
}

// The account that is the agent's own on this road, the bot: what it says is the agent's when the socket
// brings it back.
function agentAccountId(discord: DiscordConfig): string | null {
  return accountIdFromToken(discord.token);
}

// The number the owner's words are filed under: the person the store numbers for the owner's account, as
// the settings name it.
async function ownerNumber(archive: Store, discord: DiscordConfig): Promise<number | null> {
  const owner = discord.ownerUserId;

  return owner === null ? null : await archive.providerNumbers().providerSenderId(discordKey, owner);
}

// The voice a room is answered by, as the store wrote it down. Only the bot account's voice answers a room;
// any other voice the store holds, `own-account` among them, counts as none.
async function roomVoice(archive: Store, chatId: number): Promise<DiscordAccount["voice"] | null> {
  const voice = await archive.chats().roomVoice(discordKey, chatId);

  return voice === "bot-account" ? voice : null;
}

// The owner's one-to-one with the agent, where the settings name the channel and the store has numbered it. A
// DM channel says it is a DM and not whose, so the road is told rather than taking the first one it is spoken to
// in.
async function ownerRoom(): Promise<number | null> {
  const machine = chatMachine();
  const channel = discordConfig()?.ownerChannelId ?? null;

  if (machine === null || channel === null) {
    return null;
  }

  return await machine.archive.providerNumbers().knownChatId(discordKey, channel);
}

// Whether this room is the owner's private chat with the agent.
function isOwnerRoom(chatId: number, ownerRoom: number | null): boolean {
  return ownerRoom !== null && chatId === ownerRoom;
}

// The one person a room of the bot account is a one-to-one with: the recipient the store wrote down for a DM,
// else the owner for the channel the settings name as his, before a line in it has been heard.
async function privateToOf(archive: Store, discord: DiscordConfig, chatId: number): Promise<number | null> {
  const written = await archive.chats().privateRoomPerson(discordKey, chatId);

  if (written !== null || !isOwnerRoom(chatId, await ownerRoom())) {
    return written;
  }

  return await ownerNumber(archive, discord);
}

// Whether the owner's account answers a room: it is held and confirmed, it has been heard in the room, and the
// room is not the owner's one-to-one with the agent.
async function ownerAnswers(archive: Store, discord: DiscordConfig, chatId: number): Promise<boolean> {
  return accountFor(discord, "human-reader") !== null
    && ownerConfirmation().confirmed
    && !isOwnerRoom(chatId, await ownerRoom())
    && await archive.chats().ownerHeard(discordKey, chatId);
}

// The voices whose account answers a room: the bot account's in every room, and the owner's account's besides
// where it answers the room.
async function voicesIn(archive: Store, discord: DiscordConfig, chatId: number): Promise<ChatVoice[]> {
  return await ownerAnswers(archive, discord, chatId)
    ? ["bot-account", "human-reader", "human-avatar"]
    : ["bot-account"];
}

// The voice a message the owner's account wrote went out in, where this provider sent it: known by the nonce
// it went with or its words while its send awaits an answer, and by the store's mark once it has one.
async function ownerSendOf(archive: Store, chatId: number, message: DiscordMessage): Promise<OwnerVoice | null> {
  for (const awaited of awaitedEchoes) {
    if (
      (message.nonce !== null && message.nonce === awaited.nonce)
      || (message.channelId === awaited.channelId && message.text === awaited.words)
    ) {
      return awaited.voice;
    }
  }

  const voice = await archive.messages().ownerSendVoice(discordKey, chatId, message.messageId);

  return voice !== null && isOwnerVoice(voice) ? voice : null;
}

// The voice a message a person's own account wrote went out in, where the road sent it: the mark the service
// leaves at the gateway with the call's answer (docs/people.md, 「What comes back down the socket」).
async function personSendOf(archive: Store, chatId: number, message: DiscordMessage): Promise<ChatVoice | null> {
  const voice = await archive.messages().personSendVoice(discordKey, chatId, message.messageId);

  return voice === "human-reader" || voice === "human-avatar" ? voice : null;
}

// Who the agent is in a room: the bot account, which answers every room.
async function identityIn(archive: Store, discord: DiscordConfig): Promise<number | null> {
  const id = agentAccountId(discord);

  return id === null ? null : await archive.providerNumbers().providerSenderId(discordKey, id);
}

// The channels this run has asked the platform about, so a group DM is asked once and not at every
// message said in it.
const askedChannels = new Set<string>();

// Whether a channel with no guild is a DM of the bot account, asked of the platform once a run,
// and its recipient written down as the person it is a one-to-one with. A call that fails is asked again
// at the next message.
async function learnDirect(road: DiscordRoad, chatId: number, channelId: string): Promise<void> {
  if (askedChannels.has(channelId)) {
    return;
  }

  askedChannels.add(channelId);

  try {
    const recipient = await directRecipient(road.account, channelId);

    if (recipient !== null) {
      const person = recipient === road.discord.ownerUserId
        ? await ownerNumber(road.archive, road.discord)
        : await road.archive.providerNumbers().providerSenderId(discordKey, recipient);

      await road.archive.chats().setPrivateRoom(discordKey, chatId, person);
    }
  } catch (error) {
    askedChannels.delete(channelId);
    console.error(`discord: could not ask what channel ${channelId} is:`, error);
  }
}

// One message kept and handed to the service, marked first so a socket that reads it again after a
// reconnect finds it already handed over. A hand-over that did not go takes the mark off again.
async function hand(archive: Store, service: Service, kept: KeptMessage): Promise<void> {
  if (!archive.messages().markHandedOver(kept)) {
    return;
  }

  try {
    await service.handOver(kept.chatId, kept.messageId, kept.message);
  } catch (error) {
    archive.messages().unmarkHandedOver(kept);
    throw error;
  }
}

// One gateway message, turned into the message the store keeps and handed to the service.
// - The agent's own words come back down the socket, and they are kept rather than answered.
// - A message delivered again after a reconnect is one snowflake and one number, and it is handed on once.
export async function handleDiscordMessage(road: DiscordRoad, message: DiscordMessage): Promise<void> {
  const { archive, discord, service, account } = road;
  const chatId = await archive.providerNumbers().providerChatId(discordKey, message.channelId, "");

  // A message taken back leaves the record as it was: the record is what was said.
  if (message.kind === "deleted") {
    return;
  }

  await archive.chats().setRoomVoice(discordKey, chatId, account.voice);

  if (message.guildId !== null) {
    await archive.chats().setRoomGuild(discordKey, chatId, message.guildId);
  }

  const fromOwner = message.authorId !== "" && message.authorId === discord.ownerUserId;
  // A message the owner's account wrote is this provider's own where it sent it, and otherwise shows the
  // owner's account is in the room.
  const ownerSent = fromOwner ? await ownerSendOf(archive, chatId, message) : null;

  if (fromOwner && ownerSent === null) {
    await archive.chats().markOwnerHeard(discordKey, chatId);
  }

  // An account the person road speaks through, the owner's account besides: its line is this provider's own
  // where the road marked it or it begins with a learnt mark, and otherwise that person's own words, filed
  // under their number like any other member's. Only the owner's account shows a room is one it is in.
  const fromPerson = !fromOwner && message.authorId !== "" && await archive.chats().personAccount(discordKey, message.authorId);
  const personSent = fromPerson ? await personSendOf(archive, chatId, message) : null;
  // The voice this line went out in through an account this provider sends through, where it did.
  const sentVoice: ChatVoice | null = ownerSent ?? personSent;

  // A line of the avatar's: one it sent, or one from an account it speaks through whose typed words begin with
  // a learnt mark. It is the agent's, handed over under the room's identity with its words as they stand, the
  // tag on; with no bot account there is no identity to hand it under, and it stays that account's own line.
  const identity = await identityIn(archive, discord);
  const avatarLine = identity !== null
    && (sentVoice === "human-avatar" || ((fromOwner || fromPerson) && archive.avatarMarks().leading(message.text) !== null));

  if (avatarLine && sentVoice === null) {
    if (fromPerson) {
      await archive.messages().markPersonSend(discordKey, chatId, message.messageId, "human-avatar");
    } else {
      await archive.messages().markOwnerSend(discordKey, chatId, message.messageId, "human-avatar");
    }
  }

  const own = (message.authorId !== "" && message.authorId === agentAccountId(discord))
    || sentVoice !== null
    || avatarLine;
  const writerId = fromOwner
    ? await ownerNumber(archive, discord)
    : await archive.providerNumbers().providerSenderId(discordKey, message.authorId);

  // Whoever writes in a room is one its members are asked after (docs/discord.md, 「The members of a room」).
  if (message.authorId !== "" && writerId !== null) {
    await archive.chats().markWriter(discordKey, chatId, writerId);
  }

  const origin = message.kind === "edited" ? "edit" : "live";
  let kept: KeptMessage = {
    chatId,
    messageId: await archive.messages().assignMessageId(discordKey, chatId, message.messageId),
    message: {
      origin,
      senderId: avatarLine ? identity : writerId,
      senderName: avatarLine || (own && sentVoice !== "human-reader") ? senderName() : message.authorName,
      sentAt: message.sentAt,
      text: wordsOf(message),
      replyToMessageId: message.replyToId === null
        ? null
        : await archive.messages().messageIdOf(discordKey, chatId, message.replyToId),
      via: discordKey,
      album: null,
      mode: avatarLine ? "human-avatar" : sentVoice ?? account.voice,
      context: {
        senderUsername: message.authorName,
        spokenText: message.text,
        metadata: message,
        carriesFile: message.files.length > 0,
      },
      room: {},
      files: [],
      gathering: false,
    },
  };

  // The agent's own words are kept and never routed: a road that answered its own answer would talk to
  // itself for ever. The send may already have kept this message, so this is the second keeper of it and
  // adds nothing where it is already there. An edit is handed over all the same, so the receiving side
  // replaces the message it holds.
  if (own) {
    if (message.kind === "edited") {
      await service.handOver(kept.chatId, kept.messageId, kept.message);
    } else {
      await archive.messages().insertMessageIfAbsent(kept);
    }

    return;
  }

  if (message.guildId === null) {
    await learnDirect(road, chatId, message.channelId);
  }

  // What the provider already knows of the room travels with the hand-over, so the receiver need not ask.
  kept = {
    ...kept,
    message: {
      ...kept.message,
      room: {
        identity,
        privateTo: await privateToOf(archive, discord, chatId),
      },
    },
  };

  if (message.kind === "edited") {
    await service.handOver(kept.chatId, kept.messageId, kept.message);

    return;
  }

  await hand(archive, service, kept);
}

// A person starting to type, told to the service as a mark of Discord's own ten seconds. Only a channel already
// numbered is told of, since no other is a room the receiving side holds; the bot account is never told of,
// nor the owner's account where the start is this provider's own typing through it coming back.
export async function handleTyping(road: DiscordRoad, typing: DiscordTyping, now = Date.now()): Promise<void> {
  const { archive, discord, service } = road;
  const fromOwner = typing.userId === discord.ownerUserId;
  const ownTyping = fromOwner && now - (ownerTypedAt.get(typing.channelId) ?? Number.NEGATIVE_INFINITY) < discordPolicy.typing_lasts_ms;

  if (typing.userId === agentAccountId(discord) || ownTyping) {
    return;
  }

  const chatId = await archive.providerNumbers().knownChatId(discordKey, typing.channelId);

  if (chatId === null) {
    return;
  }

  const personId = fromOwner
    ? await ownerNumber(archive, discord)
    : await archive.providerNumbers().providerSenderId(discordKey, typing.userId);

  if (personId === null) {
    return;
  }

  await service.typingMarked({ via: discordKey, roomId: chatId, personId, on: true, lastsMs: discordPolicy.typing_lasts_ms });
}

// People's presence as the service takes it: each beside the rooms they stand in, every numbered channel of a
// guild they were heard in and their DM with the agent. A person who stands in no numbered room is left out,
// given no number where they have none, and the bot account is never told of.
export async function presenceInRooms(road: DiscordRoad, people: HeldPresence[]): Promise<PersonInRooms[]> {
  const { archive, discord } = road;
  const told: PersonInRooms[] = [];

  for (const person of people) {
    if (person.userId === agentAccountId(discord)) {
      continue;
    }

    const guildRooms = (await Promise.all(person.guildIds.map((guildId) => archive.chats().guildRooms(discordKey, guildId)))).flat();
    const personId = person.userId === discord.ownerUserId
      ? await ownerNumber(archive, discord)
      : guildRooms.length === 0
        ? await archive.providerNumbers().knownSenderId(discordKey, person.userId)
        : await archive.providerNumbers().providerSenderId(discordKey, person.userId);

    if (personId === null) {
      continue;
    }

    const roomIds = [...new Set([...guildRooms, ...await archive.chats().privateRoomsOf(discordKey, personId)])];

    if (roomIds.length > 0) {
      told.push({ personId, state: person.state, lastSeenAt: null, roomIds });
    }
  }

  return told;
}

let socket: DiscordSocket | null = null;
let stopConfirming: (() => void) | null = null;
let stopCheckingPresence: (() => void) | null = null;
// Whether the bot account's socket runs: from a session's ready or resume until it closes.
let socketRuns = false;
// Whether the session the socket runs asked for the presence intent.
let sessionPresence = false;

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

// What the gateway's routes ask of the provider (docs/api.md, 「Rooms」, 「Sends」, 「Health」 and
// 「A person's account」).
export interface DiscordProvider {
  key: string;
  configured(): string | null;
  health(): { ready: boolean; reason: string | null };
  start(deps: { archive: Store; service: Service }): void;
  stop(): void;
  room(chatId: number): Promise<ProviderRoom | null>;
  roomChannel(chatId: number, messageId?: number | null): Promise<RoomChannel | null>;
  people(users: string[], numbers: number[]): Promise<{ people: PersonNumber[] }>;
  personRooms(account: number, rooms: PersonRoomAsk[]): Promise<{ rooms: PersonRoomHeld[] }>;
  personSend(request: PersonSend): Promise<{ messageId: number | null }>;
  personHeard(request: PersonHeard, service: Service): Promise<{ handed: boolean }>;
  privateRoom(person: number): Promise<number | null>;
  ownerAccount(): OwnerConfirmation;
  hearing(): { peopleTyping: Heard; presence: Heard };
  send(request: ChatSendRequest): Promise<ChatSent>;
}

// What the platform calls a channel, asked of the platform. A gateway message carries the channel's id and
// never its name, and a direct message has no name at all.
async function roomTitle(channelId: string): Promise<string | null> {
  const discord = discordConfig();

  if (discord === null) {
    return null;
  }

  try {
    return await channelName(botAccount(discord), channelId);
  } catch (error) {
    console.error(`discord: could not read what channel ${channelId} is called:`, error);

    return null;
  }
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
    await channelOf(botAccount(discord), channelId);
    sees = true;
  } catch {
    sees = false;
  }

  botSight.set(channelId, { sees, at: Date.now() });

  return sees;
}

// What a guild channel read through a person's account alone is: no socket of this provider stands in it, so it
// has no identity, and only a person's own voices speak in it.
async function personChannelRoomOf(archive: Store, chatId: number, channelId: string): Promise<ProviderRoom | null> {
  const marked = await archive.chats().personChannelRoom(discordKey, chatId);

  if (marked === null || await botReads(channelId, await archive.chats().roomGuild(discordKey, chatId))) {
    return null;
  }

  return {
    id: chatId,
    owns: true,
    identity: null,
    privateTo: null,
    title: marked.title === "" ? await roomTitle(channelId) : marked.title,
    modes: ["human-reader", "human-avatar"],
  };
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
  const chatId = await archive.providerNumbers().providerChatId(discordKey, message.channelId, title);

  if (await botReads(message.channelId, message.guildId)) {
    return { handed: false };
  }

  if (message.guildId !== null) {
    await archive.chats().setRoomGuild(discordKey, chatId, message.guildId);
  }

  await archive.chats().setPersonChannelRoom(discordKey, chatId, title);

  if (line.account !== "") {
    await archive.chats().markPersonAccount(discordKey, line.account);
  }

  const identity = line.account === "" ? null : await archive.providerNumbers().providerSenderId(discordKey, line.account);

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
  const writerId = message.authorId === "" ? null : await archive.providerNumbers().providerSenderId(discordKey, message.authorId);
  const kept: KeptMessage = {
    chatId,
    messageId: await archive.messages().assignMessageId(discordKey, chatId, message.messageId),
    message: {
      origin: message.kind === "edited" ? "edit" : "live",
      senderId: writerId,
      senderName: message.authorName,
      sentAt: message.sentAt,
      text: wordsOf(message),
      replyToMessageId: message.replyToId === null
        ? null
        : await archive.messages().messageIdOf(discordKey, chatId, message.replyToId),
      via: discordKey,
      album: null,
      mode: sentVoice ?? "human-reader",
      context: {
        senderUsername: message.authorName,
        spokenText: message.text,
        metadata: message,
        carriesFile: message.files.length > 0,
      },
      room,
      files: [],
      gathering: false,
    },
  };

  // The road's own line comes back down the account's socket. Its send numbered it and the receiving side
  // holds it from the send's answer, so it is neither kept again nor answered.
  if (sentVoice !== null) {
    return { handed: false };
  }

  if (message.kind === "edited") {
    await service.handOver(kept.chatId, kept.messageId, kept.message, request.account);

    return { handed: true };
  }

  if (!archive.messages().markHandedOver(kept)) {
    return { handed: false };
  }

  try {
    await service.handOver(kept.chatId, kept.messageId, kept.message, request.account);
  } catch (error) {
    archive.messages().unmarkHandedOver(kept);
    throw error;
  }

  return { handed: true };
}

export const discordProvider: DiscordProvider = {
  key: discordKey,
  configured: () => (discordConfig() === null ? botTokenMissing : null),

  // Ready while the gateway serves, unless a bot token is set that Discord has not accepted: with no token the
  // provider is not configured, which is a mode down rather than a gateway failing, and the answer says so.
  health() {
    if (discordConfig() === null) {
      return { ready: true, reason: botTokenMissing };
    }

    const { accepted, reason } = botTokenAnswer();

    return { ready: accepted, reason };
  },

  start(deps) {
    const discord = discordConfig();

    if (discord === null) {
      return;
    }

    stopConfirming = keepConfirming(discord);
    forgetBotToken();
    void confirmBotToken(discord);

    const account = botAccount(discord);
    const road: DiscordRoad = { discord, archive: deps.archive, service: deps.service, account };
    const book = new PresenceBook(async (people, whole) => {
      await road.service.presenceChanged({ via: discordKey, people: await presenceInRooms(road, people), whole });
    });

    // A message whose handling failed is said and left; a hand-over that did not go is offered again when
    // the socket reads the message again, so a failure never takes the process down. A typing mark or a
    // presence change that could not be told is said and left, since the next one tells the present.
    socket = openGateway(account, {
      asksPresence: () => {
        sessionPresence = presenceGrant().heard;

        return sessionPresence;
      },
      presenceRefused: () => {
        sessionPresence = false;
        refusePresence();
      },
      tokenRejected: () => rejectBotToken("the socket closed with authentication failed"),
      opened: (guildIds) => {
        socketRuns = true;
        acceptBotToken();

        if (guildIds !== null) {
          botGuilds.started(guildIds);
        }

        if (guildIds !== null && sessionPresence) {
          book.started(guildIds);
        }
      },
      closed: () => {
        socketRuns = false;
        book.ended();
      },
      message: (message) => {
        handleDiscordMessage(road, message).catch((error: unknown) => {
          console.error(`discord: message ${message.messageId} in channel ${message.channelId} failed:`, error);
        });
      },
      typing: (typing) => {
        handleTyping(road, typing).catch((error: unknown) => {
          console.error(`discord: a typing start in channel ${typing.channelId} could not be told:`, error);
        });
      },
      presence: (presence) => {
        if (sessionPresence) {
          book.update(presence);
        }
      },
      guild: (guild) => {
        botGuilds.joined(guild.guildId);

        if (sessionPresence) {
          book.guild(guild);
        }
      },
      guildLeft: (guildId) => botGuilds.left(guildId),
    });
    // A grant newly found opens the socket again, so its next identify asks for the presence intent.
    stopCheckingPresence = keepCheckingPresence(account, () => socket?.renew());
  },

  stop() {
    socket?.stop();
    socket = null;
    stopConfirming?.();
    stopConfirming = null;
    stopCheckingPresence?.();
    stopCheckingPresence = null;
    socketRuns = false;
    botGuilds.ended();
  },

  // What the bot account's socket hears beside messages: typing while it runs, and presence while it runs on a
  // session that asked for the granted intent.
  hearing() {
    if (discordConfig() === null) {
      return { peopleTyping: { heard: false, reason: botTokenMissing }, presence: { heard: false, reason: botTokenMissing } };
    }

    const closed = { heard: false, reason: "the bot account's socket is not open" };
    const grant = presenceGrant();
    let presence: Heard;

    if (!grant.heard) {
      presence = grant;
    } else if (!socketRuns) {
      presence = closed;
    } else if (!sessionPresence) {
      presence = { heard: false, reason: "the bot account's socket has not yet asked for the presence intent" };
    } else {
      presence = { heard: true, reason: null };
    }

    return { peopleTyping: socketRuns ? { heard: true, reason: null } : closed, presence };
  },

  // Whether the gateway has confirmed the owner's account, from its last check; no call is made to answer.
  ownerAccount: () => (discordConfig() === null ? { confirmed: false, reason: botTokenMissing } : ownerConfirmation()),

  // What the provider knows of a room, or null where the number is not one of its rooms.
  async room(chatId) {
    const machine = chatMachine();
    const channel = await roomOf(chatId);
    const discord = discordConfig();

    if (machine === null || channel === null || discord === null) {
      return null;
    }

    const { archive } = machine;
    // A person's own one-to-one: the bot account is not in the channel, so the room has no identity there and
    // the bot's voice says nothing in it (docs/people.md, 「Numbers」).
    const person = await archive.chats().personRoom(discordKey, chatId);

    if (person !== null) {
      const parts = personPartsOf(channel);

      return {
        id: chatId,
        owns: true,
        identity: null,
        privateTo: person.senderId,
        title: person.title === "" ? await roomTitle(parts?.channel ?? channel) : person.title,
        modes: ["human-reader", "human-avatar"],
      };
    }

    const personChannel = await personChannelRoomOf(archive, chatId, channel);

    if (personChannel !== null) {
      return personChannel;
    }

    return {
      id: chatId,
      owns: true,
      identity: await identityIn(archive, discord),
      privateTo: await privateToOf(archive, discord, chatId),
      title: await roomTitle(channel),
      modes: await voicesIn(archive, discord, chatId),
    };
  },

  // The channel a room's number stands for, whose person road's own one-to-one it is where it is one, and the
  // platform's own id of the message number the call named, where the store holds one. Null where the number is
  // none of this provider's rooms. Nothing of it is asked of Discord (docs/api.md, 「A person's account」).
  async roomChannel(chatId, messageId = null) {
    const native = await roomOf(chatId);

    if (native === null) {
      return null;
    }

    const machine = chatMachine();
    const held = messageId === null || machine === null
      ? null
      : await machine.archive.messages().nativeMessageId(discordKey, chatId, messageId);
    const person = personPartsOf(native);

    return person === null
      ? { channelId: native, personAccount: null, messageId: held }
      : { channelId: person.channel, personAccount: Number(person.account), messageId: held };
  },

  // The number of each Discord account named, given on first sight as the socket gives one, and the account
  // behind each number named. A number no account holds names nobody and is left out of the answer.
  async people(users, numbers) {
    const machine = chatMachine();

    if (machine === null) {
      throw notReady();
    }

    const { archive } = machine;
    const pairs = new Map<string, number>();

    for (const user of users) {
      if (!pairs.has(user)) {
        pairs.set(user, await archive.providerNumbers().providerSenderId(discordKey, user));
      }
    }

    for (const number of numbers) {
      const user = await archive.providerNumbers().personNative(discordKey, number);

      if (user !== null && !pairs.has(user)) {
        pairs.set(user, number);
      }
    }

    return { people: [...pairs].map(([user, number]) => ({ user, number })) };
  },

  // A person's own one-to-ones numbered under the native id each is known by, each beside the person it is
  // private to and titled by the name newly named; a guild's channel numbered under its own id, as the bot
  // account's socket numbers it, and marked as read through people's accounts where the bot does not read it.
  // A channel already numbered keeps its number (docs/people.md, 「Numbers」).
  async personRooms(account, rooms) {
    const machine = chatMachine();

    if (machine === null) {
      throw notReady();
    }

    const { archive } = machine;
    const spoken = String(account);
    const held: PersonRoomHeld[] = [];

    for (const room of rooms) {
      if (room.guild !== null) {
        const roomId = await archive.providerNumbers().providerChatId(discordKey, room.channel, room.title);
        const reads = await botReads(room.channel, room.guild);

        await archive.chats().setRoomGuild(discordKey, roomId, room.guild);

        if (!reads) {
          await archive.chats().setPersonChannelRoom(discordKey, roomId, room.title);
        }

        held.push({ channel: room.channel, roomId, privateTo: null, botReads: reads });
        continue;
      }

      // A one-to-one names the person it is with; a group conversation names nobody and is private to nobody.
      const privateTo = room.user === "" ? null : await archive.providerNumbers().providerSenderId(discordKey, room.user);
      const roomId = await archive.providerNumbers().providerChatId(discordKey, personNativeId(spoken, room.channel), room.title);

      await archive.chats().setPersonRoom(discordKey, roomId, spoken, privateTo, room.title);
      held.push({ channel: room.channel, roomId, privateTo, botReads: false });
    }

    return { rooms: held };
  },

  // A line read through a person's own account: a one-to-one's or a group conversation's numbered under the native
  // id the road knows it by, beside the person a one-to-one is private to, and a guild channel's under the channel's own id; its writer and its
  // message numbered, and the line handed over naming the account (docs/people.md, 「Reading」).
  async personHeard(request, service) {
    const machine = chatMachine();

    if (machine === null) {
      throw notReady();
    }

    const { archive } = machine;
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
    const other = line.recipients.find((user) => typeof user.id === "string" && user.id !== line.account) ?? line.recipients[0];
    const otherId = line.title === null && typeof other?.id === "string" ? other.id : null;
    const title = line.title ?? userName(other);
    const privateTo = otherId === null ? null : await archive.providerNumbers().providerSenderId(discordKey, otherId);
    const chatId = await archive.providerNumbers().providerChatId(discordKey, personNativeId(spoken, message.channelId), title);

    await archive.chats().setPersonRoom(discordKey, chatId, spoken, privateTo, title);

    if (line.account !== "") {
      await archive.chats().markPersonAccount(discordKey, line.account);
    }

    const identity = line.account === "" ? null : await archive.providerNumbers().providerSenderId(discordKey, line.account);

    return await handPersonLine(archive, service, request, message, chatId, { identity, privateTo });
  },

  // A line that went out through a person's own account: its mark learnt, the account written down as one the
  // road speaks through, and the message marked as this provider's own — the same mark a send through the
  // owner's account leaves — answered with the number it is numbered under.
  async personSend(request) {
    const machine = chatMachine();

    if (machine === null) {
      throw notReady();
    }

    const { archive } = machine;

    if (request.prefix !== null) {
      archive.avatarMarks().learn(request.prefix);
    }

    if (request.account !== "") {
      await archive.chats().markPersonAccount(discordKey, request.account);
    }

    if (request.message === null) {
      return { messageId: null };
    }

    const messageId = await archive.messages().assignMessageId(discordKey, request.roomId, request.message);

    await archive.messages().markPersonSend(discordKey, request.roomId, request.message, request.voice);

    return { messageId };
  },

  // A person's one-to-one with the bot account: the channel the settings name as the owner's for the owner, else
  // a DM the store has written down as theirs, the first numbered where there are several. Null where none is
  // held: the bot account opens no conversation as itself, so none is opened to answer (docs/api.md, 「Private
  // rooms」).
  privateRoom: async (person) => {
    const machine = chatMachine();
    const discord = discordConfig();

    if (machine === null || discord === null) {
      return null;
    }

    const { archive } = machine;
    const owners = await ownerRoom();

    if (owners !== null && person === await ownerNumber(archive, discord)) {
      return owners;
    }

    const rooms = await archive.chats().privateRoomsOf(discordKey, person);

    return rooms.length === 0 ? null : Math.max(...rooms);
  },

  async send(request) {
    if (!can.has(request.kind)) {
      throw new Refusal("unsupported-capability", `This provider cannot perform a ${request.kind} send.`, 422);
    }

    // A person's typing goes only in their own voice, and this provider types only as the bot account and the
    // owner's account, neither of which a send names by an account.
    if (request.kind === "typing" && request.accountId !== undefined && request.accountId !== null) {
      throw platformRefusal(
        `This provider shows typing only in the bot account and the owner's account, not for account ${request.accountId}.`,
      );
    }

    const machine = chatMachine();
    const discord = discordConfig();

    if (discord === null || machine === null) {
      throw notReady();
    }

    const { archive } = machine;
    const channelId = await archive.providerNumbers().providerRoom(discordKey, request.roomId);

    if (channelId === null) {
      throw platformRefusal(`There is no room ${request.roomId}.`);
    }

    // A person's own one-to-one: no socket of this provider stands in that channel, so no send this gateway
    // performs goes into it, whoever the voice it names (docs/people.md, 「Numbers」).
    if (await archive.chats().personRoom(discordKey, request.roomId) !== null) {
      throw platformRefusal(`Room ${request.roomId} is a person's own one-to-one, which that person's own account speaks in alone.`);
    }

    // A guild channel read through people's own accounts alone: the bot account is not in it either.
    if (await personChannelRoomOf(archive, request.roomId, channelId) !== null) {
      throw platformRefusal(`Room ${request.roomId} is a channel the bot account is not in, which people's own accounts speak in alone.`);
    }

    // The voice this send speaks with — the one it names, else the room's, else the bot's — and the account
    // that voice is. An account made for the agent is never held.
    const voice = request.mode ?? await roomVoice(archive, request.roomId) ?? "bot-account";
    const account = accountFor(discord, voice);

    if (account === null) {
      throw platformRefusal(`That account cannot send: ${voiceMissing(discord, voice)}.`);
    }

    if (!account.bot) {
      const owner = ownerConfirmation();

      if (!owner.confirmed) {
        throw platformRefusal(`That account cannot send: ${owner.reason ?? "the owner's account is not confirmed"}.`);
      }

      if (!ownerKinds.has(request.kind)) {
        throw platformRefusal(`The owner's account does not send a ${request.kind}.`);
      }

      if (!await ownerAnswers(archive, discord, request.roomId)) {
        throw platformRefusal(`The owner's account does not answer room ${request.roomId}.`);
      }
    }

    // Every call on the owner's account keeps the provider's pace; the bot account's go as they come.
    const paced = <T>(work: () => Promise<T>): Promise<T> =>
      account.bot ? work() : onOwnerAccount(discord, work);
    // Every kind that points at a message points at one of the store's numbers, and what goes out has to
    // name the platform's own.
    const nativeOf = async (messageId: number): Promise<string | null> =>
      archive.messages().nativeMessageId(discordKey, request.roomId, messageId);

    if (request.kind === "typing") {
      if (request.fields.on) {
        // Written down before the call, since Discord may tell the start down the socket before it answers.
        if (!account.bot) {
          ownerTypedAt.set(channelId, Date.now());
        }

        await paced(() => typing(account, channelId));
      }

      return { messageId: null, missed: [] };
    }

    // The prefix the words of this send go out behind, which only words need. The prefix of a send in the avatar's
    // voice is learnt before the call, since the line can come back down the socket before Discord answers.
    const prefix = prefixFor(voice, request);

    if (prefix !== null) {
      archive.avatarMarks().learn(prefix);
    }

    if (request.kind === "reaction" || request.kind === "pin" || request.kind === "edit") {
      const native = await nativeOf(request.fields.messageId);

      if (native === null) {
        throw platformRefusal(`There is no message ${request.fields.messageId}.`);
      }

      if (request.kind === "reaction") {
        // An empty emoji takes the agent's own reaction off, which is the same path the other way.
        await react(account, channelId, native, request.fields.emoji, request.fields.emoji !== "");
      } else if (request.kind === "pin") {
        await pin(account, channelId, native, request.fields.on);
      } else {
        // The owner's account edits only what it sent here itself.
        if (!account.bot && await archive.messages().ownerSendVoice(discordKey, request.roomId, native) === null) {
          throw platformRefusal(`The owner's account did not send message ${request.fields.messageId}.`);
        }

        const words = wordsIn(voice, request.fields.text, prefix);

        await paced(() => editMessage(account, channelId, native, words));
      }

      return { messageId: request.fields.messageId, missed: [] };
    }

    const replyTo = request.replyToMessageId === undefined || request.replyToMessageId === null
      ? null
      : await nativeOf(request.replyToMessageId);
    const ownerVoice = account.voice;
    const sent = isOwnerVoice(ownerVoice)
      ? await paced(() => ownerWords(archive, request.roomId, ownerVoice, account, channelId, request, replyTo, prefix))
      : await outgoing(account, channelId, discord, request, replyTo);

    if (sent.id === null) {
      return { messageId: null, missed: [] };
    }

    // The number the store gives the message that went out. The same message comes back down the
    // gateway a moment later and is kept there, under this same number.
    const messageId = await archive.messages().assignMessageId(discordKey, request.roomId, sent.id);

    return { messageId, missed: [] };
  },
};

// The one call a send of words through the owner's account turns into: the words in its voice, sent with a
// nonce and awaited back until the store holds the message's id as sent through the owner's account.
async function ownerWords(
  archive: Store,
  chatId: number,
  voice: OwnerVoice,
  api: DiscordCall,
  channelId: string,
  request: ChatSendRequest,
  replyTo: string | null,
  prefix: string | null,
): Promise<{ id: string | null }> {
  if (request.kind !== "text") {
    throw platformRefusal(`The owner's account does not send a ${request.kind}.`);
  }

  const words = wordsIn(voice, request.fields.text, prefix);
  const awaited: AwaitedEcho = { channelId, nonce: crypto.randomUUID().replaceAll("-", "").slice(0, 25), words, voice };

  awaitedEchoes.add(awaited);

  try {
    const id = await sendMessage(api, channelId, words, replyTo, awaited.nonce);

    if (id !== null) {
      await archive.messages().markOwnerSend(discordKey, chatId, id, voice);
    }

    return { id };
  } finally {
    awaitedEchoes.delete(awaited);
  }
}

// The one call a send of words, a picture, a file or a sticker turns into. A sticker this application has
// not been given an id for is refused by name rather than sent as nothing.
async function outgoing(
  api: DiscordCall,
  channelId: string,
  discord: DiscordConfig,
  request: ChatSendRequest,
  replyTo: string | null,
): Promise<{ id: string | null }> {
  switch (request.kind) {
    case "text":
      return { id: await sendMessage(api, channelId, request.fields.text, replyTo) };
    case "photo":
      return { id: await sendImage(api, channelId, request.fields.imageUrl, request.fields.caption ?? undefined, replyTo) };
    case "document":
      return { id: await sendFile(api, channelId, Buffer.from(request.fields.bytes, "base64"), request.fields.fileName, replyTo) };
    case "sticker": {
      const stickerId = discord.stickers[request.fields.emoji];

      if (stickerId === undefined) {
        throw platformRefusal(`No sticker is paired with ${request.fields.emoji}.`);
      }

      return { id: await sendSticker(api, channelId, stickerId) };
    }
    default:
      throw new Refusal("unsupported-capability", `This provider cannot perform a ${request.kind} send.`, 422);
  }
}
