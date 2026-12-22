// The sends the bot account performs in a room (docs/api.md, 「Sends」).

import { chatMachine } from "./machine";
import { discordPolicy } from "./settings";
import { editMessage, pin, react, sendFile, sendImage, sendMessage, sendSticker, typing } from "./api";
import { discordConfig, voiceMissing } from "./config";
import { Refusal, notReady, platformRefusal } from "./chat";
import { personChannelRoomOf } from "./person_road";

import type { DiscordConfig } from "./config";
import type { ChatSendRequest, ChatSent } from "./chat";

// The kinds of send the provider performs, as its declaration carries them.
const can = new Set(discordPolicy.can);

export async function send(request: ChatSendRequest): Promise<ChatSent> {
  if (!can.has(request.kind)) {
    throw new Refusal("unsupported-capability", `This provider cannot perform a ${request.kind} send.`, 422);
  }

  // A person's typing goes only in their own voice, and this provider types only as the bot account, which a
  // send names by no account.
  if (request.kind === "typing" && request.accountId !== undefined && request.accountId !== null) {
    throw platformRefusal(`This provider shows typing only in the bot account, not for account ${request.accountId}.`);
  }

  const machine = chatMachine();
  const discord = discordConfig();

  if (discord === null || machine === null) {
    throw notReady();
  }

  const { archive } = machine;
  const channelId = await archive.providerNumbers().providerRoom(request.roomId);

  if (channelId === null) {
    throw platformRefusal(`There is no room ${request.roomId}.`);
  }

  // A person's own one-to-one: no socket of this provider stands in that channel, so no send this gateway
  // performs goes into it, whoever the voice it names (docs/people.md, 「Numbers」).
  if (await archive.chats().personRoom(request.roomId) !== null) {
    throw platformRefusal(`Room ${request.roomId} is a person's own one-to-one, which that person's own account speaks in alone.`);
  }

  // A guild channel read through people's own accounts alone: the bot account is not in it either.
  if (await personChannelRoomOf(archive, request.roomId, channelId) !== null) {
    throw platformRefusal(`Room ${request.roomId} is a channel the bot account is not in, which people's own accounts speak in alone.`);
  }

  // The voice this send speaks with: the one it names, else the bot's. The bot account is the only one held
  // here: a person's own account speaks through the service on their node, and an account made for the agent
  // is never held.
  const voice = request.mode ?? "bot-account";

  if (voice !== "bot-account") {
    throw platformRefusal(`That account cannot send: ${voiceMissing(voice)}.`);
  }

  // Every kind that points at a message points at one of the store's numbers, and what goes out has to
  // name the platform's own.
  const nativeOf = async (messageId: number): Promise<string | null> =>
    archive.messages().nativeMessageId(request.roomId, messageId);

  if (request.kind === "typing") {
    if (request.fields.on) {
      await typing(discord, channelId);
    }

    return { messageId: null, missed: [] };
  }

  if (request.kind === "reaction" || request.kind === "pin" || request.kind === "edit") {
    const native = await nativeOf(request.fields.messageId);

    if (native === null) {
      throw platformRefusal(`There is no message ${request.fields.messageId}.`);
    }

    if (request.kind === "reaction") {
      // An empty emoji takes the agent's own reaction off, which is the same path the other way.
      await react(discord, channelId, native, request.fields.emoji, request.fields.emoji !== "");
    } else if (request.kind === "pin") {
      await pin(discord, channelId, native, request.fields.on);
    } else {
      await editMessage(discord, channelId, native, request.fields.text);
    }

    return { messageId: request.fields.messageId, missed: [] };
  }

  const replyTo = request.replyToMessageId === undefined || request.replyToMessageId === null
    ? null
    : await nativeOf(request.replyToMessageId);
  const sent = await outgoing(discord, channelId, request, replyTo);

  if (sent.id === null) {
    return { messageId: null, missed: [] };
  }

  // The number the store gives the message that went out. The same message comes back down the
  // gateway a moment later and is kept there, under this same number.
  const messageId = await archive.messages().assignMessageId(request.roomId, sent.id);

  return { messageId, missed: [] };
}

// The one call a send of words, a picture, a file or a sticker turns into. A sticker this application has
// not been given an id for is refused by name rather than sent as nothing.
async function outgoing(
  discord: DiscordConfig,
  channelId: string,
  request: ChatSendRequest,
  replyTo: string | null,
): Promise<{ id: string | null }> {
  switch (request.kind) {
    case "text":
      return { id: await sendMessage(discord, channelId, request.fields.text, replyTo) };
    case "photo":
      return { id: await sendImage(discord, channelId, request.fields.imageUrl, request.fields.caption ?? undefined, replyTo) };
    case "document":
      return { id: await sendFile(discord, channelId, Buffer.from(request.fields.bytes, "base64"), request.fields.fileName, replyTo) };
    case "sticker": {
      const stickerId = discord.stickers[request.fields.emoji];

      if (stickerId === undefined) {
        throw platformRefusal(`No sticker is paired with ${request.fields.emoji}.`);
      }

      return { id: await sendSticker(discord, channelId, stickerId) };
    }
    default:
      throw new Refusal("unsupported-capability", `This provider cannot perform a ${request.kind} send.`, 422);
  }
}
