// The Discord chat provider's gateway side, and the fullest surface of the providers: words, an answer
// aimed at a message, a picture, a file, a sticker, a reaction, a pin, the typing state and an edit of what
// the agent itself said. The service declares the provider and runs its dialect; what stands here reads the
// rooms, performs the sends and answers the room questions, and tells the service who is typing in a room
// and who is reachable (docs/boundary-api.md, docs/discord.md 「Typing and presence」).
//
// It reads by one account, the official bot account, on one socket. The bot is delivered a room's every
// message where the application has been given the MESSAGE_CONTENT intent, which is privileged and asked
// for in the developer portal; without it the gateway refuses the connection outright and says so
// (`gateway.ts`). Every person's own account, the administrator's among them, sends through the service, which
// runs the call on that person's node: this process makes none of those calls and holds their numbers, the
// accounts the road speaks through and the marks their lines carry (docs/people.md, 「Numbers」).
//
// Ids: a channel, a person and a message are all snowflakes — 64-bit numbers above what a number
// holds exactly — so the store numbers all three itself and the platform's ids stay strings.

import { chatMachine } from "./machine";
import { botGuilds } from "./bot_guilds";
import { channelOf } from "./api";
import { botTokenMissing, discordConfig } from "./config";
import { openGateway } from "./gateway";
import { acceptBotToken, botTokenAnswer, confirmBotToken, forgetBotToken, rejectBotToken } from "./bot";
import { PresenceBook, keepCheckingPresence, presenceGrant, refusePresence } from "./presence";
import { discordKey, identityIn } from "./hand_over";
import { handleDiscordMessage, handleTyping, presenceInRooms } from "./bot_lines";
import { people, personChannelRoomOf, personHeard, personRoomAnswer, personRooms, personSend, roomChannel, roomOf } from "./person_road";
import { send } from "./sends";

import type { Store } from "./store";
import type { Service } from "./seam";
import type { DiscordSocket } from "./gateway";
import type { DiscordRoad } from "./bot_lines";
import type { PersonHeard, PersonNumber, PersonRoomAsk, PersonRoomHeld, PersonSend, RoomChannel } from "./person_road";
import type { ChatSendRequest, ChatSent, Heard, ProviderRoom } from "./chat";

let socket: DiscordSocket | null = null;
let stopCheckingPresence: (() => void) | null = null;
// Whether the bot account's socket runs: from a session's ready or resume until it closes.
let socketRuns = false;
// Whether the session the socket runs asked for the presence intent.
let sessionPresence = false;

// What the gateway's routes ask of the provider (docs/api.md, 「Rooms」, 「Sends」, 「Health」 and
// 「A person's account」).
export interface DiscordProvider {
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
    return (await channelOf(discord, channelId)).name;
  } catch (error) {
    console.error(`discord: could not read what channel ${channelId} is called:`, error);

    return null;
  }
}

export const discordProvider: DiscordProvider = {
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

    forgetBotToken();
    void confirmBotToken(discord);

    const road: DiscordRoad = { discord, archive: deps.archive, service: deps.service };
    const book = new PresenceBook(async (people, whole) => {
      await road.service.presenceChanged({ via: discordKey, people: await presenceInRooms(road, people), whole });
    });

    // A message whose handling failed is said and left; a hand-over that did not go is offered again when
    // the socket reads the message again, so a failure never takes the process down. A typing mark or a
    // presence change that could not be told is said and left, since the next one tells the present.
    socket = openGateway(discord, {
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
    stopCheckingPresence = keepCheckingPresence(discord, () => socket?.renew());
  },

  stop() {
    socket?.stop();
    socket = null;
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
    const person = await archive.chats().personRoom(chatId);

    if (person !== null) {
      return personRoomAnswer(chatId, person.senderId, person.title);
    }

    const personChannel = await personChannelRoomOf(archive, chatId, channel);

    if (personChannel !== null) {
      return personChannel;
    }

    return {
      id: chatId,
      owns: true,
      identity: await identityIn(archive, discord),
      privateTo: await archive.chats().privateRoomPerson(chatId),
      title: await roomTitle(channel),
      modes: ["bot-account"],
    };
  },

  roomChannel,
  people,
  personRooms,
  personHeard,
  personSend,

  // A person's one-to-one with the bot account: a DM the store has written down as theirs, the first numbered
  // where there are several, answered the same way for every person. Null where none is held: the bot account
  // opens no conversation as itself, so none is opened to answer (docs/api.md, 「Private rooms」).
  privateRoom: async (person) => {
    const machine = chatMachine();
    const discord = discordConfig();

    if (machine === null || discord === null) {
      return null;
    }

    const rooms = await machine.archive.chats().privateRoomsOf(person);

    return rooms.length === 0 ? null : Math.max(...rooms);
  },

  send,
};
