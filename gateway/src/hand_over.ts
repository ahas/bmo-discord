// A Discord message turned into the one the store keeps, handed to the service once: what the bot account's
// lines and the lines a person's own account reads share.

import { discordWords, fillMarks } from "./settings";
import { accountIdFromToken } from "./config";

import type { KeptMessage, Store } from "./store";
import type { Service } from "./seam";
import type { DiscordConfig } from "./config";
import type { DiscordMessage } from "./events";
import type { ChatVoice } from "./chat";

// The name this provider is known by: written onto every message it hands over.
export const discordKey = "discord";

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

// The account that is the agent's own on this road, the bot: what it says is the agent's when the socket
// brings it back.
export function agentAccountId(discord: DiscordConfig): string | null {
  return accountIdFromToken(discord.token);
}

// The voice a message a person's own account wrote went out in, where the road sent it: the mark the service
// leaves at the gateway with the call's answer (docs/people.md, 「What comes back down the socket」).
export async function personSendOf(archive: Store, chatId: number, message: DiscordMessage): Promise<ChatVoice | null> {
  const voice = await archive.messages().personSendVoice(chatId, message.messageId);

  return voice === "human-reader" || voice === "human-avatar" ? voice : null;
}

// Who the agent is in a room: the bot account, which answers every room.
export async function identityIn(archive: Store, discord: DiscordConfig): Promise<number | null> {
  const id = agentAccountId(discord);

  return id === null ? null : await archive.providerNumbers().providerSenderId(id);
}

// One message kept and handed to the service, marked first so a socket that reads it again after a
// reconnect finds it already handed over. A hand-over that did not go takes the mark off again. Returns
// whether it was handed over now; `accountId` names the person's account a line was read through.
export async function hand(archive: Store, service: Service, kept: KeptMessage, accountId: number | null = null): Promise<boolean> {
  if (!archive.messages().markHandedOver(kept)) {
    return false;
  }

  try {
    await service.handOver(kept.chatId, kept.messageId, kept.message, accountId);
  } catch (error) {
    archive.messages().unmarkHandedOver(kept);
    throw error;
  }

  return true;
}

// A message as the store keeps it, numbered in its room, under the writer, voice and room facts its road names.
export async function keptOf(
  archive: Store,
  chatId: number,
  message: DiscordMessage,
  from: Pick<KeptMessage["message"], "senderId" | "senderName" | "mode" | "room">,
): Promise<KeptMessage> {
  return {
    chatId,
    messageId: await archive.messages().assignMessageId(chatId, message.messageId),
    message: {
      ...from,
      origin: message.kind === "edited" ? "edit" : "live",
      sentAt: message.sentAt,
      text: wordsOf(message),
      replyToMessageId: message.replyToId === null
        ? null
        : await archive.messages().messageIdOf(chatId, message.replyToId),
      via: discordKey,
      album: null,
      context: {
        senderUsername: message.authorName,
        spokenText: message.text,
        metadata: message,
        carriesFile: message.files.length > 0,
      },
      files: [],
      gathering: false,
    },
  };
}
