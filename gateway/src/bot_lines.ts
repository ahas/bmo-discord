// What the bot account's socket hears: its messages kept and handed over, typing told, and presence laid beside
// the rooms each person stands in (docs/discord.md, 「Typing and presence」).

import { discordPolicy, senderName } from "./settings";
import { directRecipient } from "./api";
import { agentAccountId, discordKey, hand, identityIn, keptOf, personSendOf } from "./hand_over";

import type { Store } from "./store";
import type { Service } from "./seam";
import type { DiscordConfig } from "./config";
import type { DiscordMessage, DiscordTyping } from "./events";
import type { HeldPresence } from "./presence";
import type { ChatVoice, PersonInRooms } from "./chat";

export interface DiscordRoad {
  discord: DiscordConfig;
  archive: Store;
  service: Service;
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
    const recipient = await directRecipient(road.discord, channelId);

    if (recipient !== null) {
      const person = await road.archive.providerNumbers().providerSenderId(recipient);

      await road.archive.chats().setPrivateRoom(chatId, person);
    }
  } catch (error) {
    askedChannels.delete(channelId);
    console.error(`discord: could not ask what channel ${channelId} is:`, error);
  }
}

// One gateway message, turned into the message the store keeps and handed to the service.
// - The agent's own words come back down the socket, and they are kept rather than answered.
// - A message delivered again after a reconnect is one snowflake and one number, and it is handed on once.
export async function handleDiscordMessage(road: DiscordRoad, message: DiscordMessage): Promise<void> {
  const { archive, discord, service } = road;
  const chatId = await archive.providerNumbers().providerChatId(message.channelId);

  // A message taken back leaves the record as it was: the record is what was said.
  if (message.kind === "deleted") {
    return;
  }

  if (message.guildId !== null) {
    await archive.chats().setRoomGuild(chatId, message.guildId);
  }

  // An account the person road speaks through: its line is this provider's own where the road marked it or it
  // begins with a learnt mark, and otherwise that person's own words, filed under their number like any other
  // member's.
  const fromPerson = message.authorId !== "" && await archive.chats().personAccount(message.authorId);
  // The voice this line went out in through an account this provider sends through, where it did.
  const sentVoice: ChatVoice | null = fromPerson ? await personSendOf(archive, chatId, message) : null;

  // A line of the avatar's: one it sent, or one from an account it speaks through whose typed words begin with
  // a learnt mark. It is the agent's, handed over under the room's identity with its words as they stand, the
  // tag on; with no bot account there is no identity to hand it under, and it stays that account's own line.
  const identity = await identityIn(archive, discord);
  const avatarLine = identity !== null
    && (sentVoice === "human-avatar" || (fromPerson && archive.avatarMarks().leading(message.text) !== null));

  if (avatarLine && sentVoice === null) {
    await archive.messages().markPersonSend(chatId, message.messageId, "human-avatar");
  }

  const own = (message.authorId !== "" && message.authorId === agentAccountId(discord))
    || sentVoice !== null
    || avatarLine;
  const writerId = await archive.providerNumbers().providerSenderId(message.authorId);

  // Whoever writes in a room is one its members are asked after (docs/discord.md, 「The members of a room」).
  if (message.authorId !== "") {
    await archive.chats().markWriter(chatId, writerId);
  }

  const kept = await keptOf(archive, chatId, message, {
    senderId: avatarLine ? identity : writerId,
    senderName: avatarLine || (own && sentVoice !== "human-reader") ? senderName() : message.authorName,
    mode: avatarLine ? "human-avatar" : sentVoice ?? "bot-account",
    room: {},
  });

  // The agent's own words are kept and never routed: a road that answered its own answer would talk to
  // itself for ever. Anyone else's carry what the provider already knows of the room, so the receiver need
  // not ask.
  if (!own) {
    if (message.guildId === null) {
      await learnDirect(road, chatId, message.channelId);
    }

    kept.message.room = { identity, privateTo: await archive.chats().privateRoomPerson(chatId) };
  }

  // An edit is handed over each time, so the receiving side replaces the message it holds.
  if (message.kind === "edited") {
    await service.handOver(kept.chatId, kept.messageId, kept.message);
  } else {
    await hand(archive, service, kept);
  }
}

// A person starting to type, told to the service as a mark of Discord's own ten seconds. Only a channel already
// numbered is told of, since no other is a room the receiving side holds; the bot account is never told of.
export async function handleTyping(road: DiscordRoad, typing: DiscordTyping): Promise<void> {
  const { archive, discord, service } = road;

  if (typing.userId === agentAccountId(discord)) {
    return;
  }

  const chatId = await archive.providerNumbers().knownChatId(typing.channelId);

  if (chatId === null) {
    return;
  }

  const personId = await archive.providerNumbers().providerSenderId(typing.userId);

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

    const guildRooms = (await Promise.all(person.guildIds.map((guildId) => archive.chats().guildRooms(guildId)))).flat();
    const personId = guildRooms.length === 0
      ? await archive.providerNumbers().knownSenderId(person.userId)
      : await archive.providerNumbers().providerSenderId(person.userId);

    if (personId === null) {
      continue;
    }

    const roomIds = [...new Set([...guildRooms, ...await archive.chats().privateRoomsOf(personId)])];

    if (roomIds.length > 0) {
      told.push({ personId, state: person.state, lastSeenAt: null, roomIds });
    }
  }

  return told;
}
