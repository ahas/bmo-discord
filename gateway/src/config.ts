// What the Discord road reads of its own environment: the platform's credentials and the agent's stickers. A
// machine with no Discord account behind it says one line at startup and goes on as before. Every person's own
// account, the administrator's among them, is reached through the service on that person's node, never here
// (docs/people.md).

import { discordPolicy } from "./settings";

import type { DiscordCall } from "./api";
import type { ChatVoice } from "./chat";

export interface DiscordConfig {
  // The bot token of the application, which the bot account mode runs on. A token is the whole of
  // what the gateway and the REST side authenticate with, and none is ever written into a log or
  // an answer.
  token: string;
  // The agent's own stickers on this platform, by the emoji a session asks for them with. Discord names
  // a sticker by an id of its own rather than by an emoji, so the pairing is this application's
  // own and is read from `BMO_DISCORD_STICKERS` as `emoji:id` pairs separated by commas.
  stickers: Record<string, string>;
}

// The sticker pairing as it is written down, ignoring anything that is not a pair.
export function parseStickers(written: string | undefined): Record<string, string> {
  const stickers: Record<string, string> = {};

  for (const pair of (written ?? "").split(",")) {
    const [emoji, id] = pair.split(":").map((part) => part.trim());

    if (emoji !== undefined && emoji !== "" && id !== undefined && id !== "") {
      stickers[emoji] = id;
    }
  }

  return stickers;
}

export const botTokenMissing = "BMO_DISCORD_TOKEN not set";

function tokenOf(written: string | undefined): string | null {
  return written === undefined || written === "" ? null : written;
}

// Null where the bot token is not set, which is the account every room is read on.
export function discordConfig(env: NodeJS.ProcessEnv = process.env): DiscordConfig | null {
  const token = tokenOf(env.BMO_DISCORD_TOKEN);

  if (token === null) {
    return null;
  }

  return {
    token,
    stickers: parseStickers(env.BMO_DISCORD_STICKERS),
  };
}

// Whose account a token is, read out of the token. A token opens with the account's own user id in
// base64 — a bot token with its application's, which is the bot's user id — so the road knows each
// of its accounts before any connection is open, which is what a room's identity has to answer from.
export function accountIdFromToken(token: string): string | null {
  const head = token.split(".")[0];

  if (head === undefined || head === "") {
    return null;
  }

  try {
    const decoded = atob(head.replaceAll("-", "+").replaceAll("_", "/"));

    return /^\d+$/.test(decoded) ? decoded : null;
  } catch {
    return null;
  }
}

// The one voice this road holds an account for: the application's bot. A person's own account, whoever the
// person, speaks through the service on their own node, and an account made for the agent is never held:
// Discord's terms forbid automating one.
export type AccountVoice = Extract<ChatVoice, "bot-account">;

// One account the road calls Discord through, and the voice it speaks with.
export interface DiscordAccount extends DiscordCall {
  voice: AccountVoice;
}

// Whether a voice is one a person's own account speaks with.
export function isPersonVoice(voice: string): boolean {
  return voice === "human-reader" || voice === "human-avatar";
}

export function botAccount(discord: DiscordConfig): DiscordAccount {
  return { token: discord.token, bot: true, voice: "bot-account" };
}

// The account a voice speaks with, or null where the road holds none for it: the bot account alone.
export function accountFor(discord: DiscordConfig, voice: ChatVoice): DiscordAccount | null {
  return voice === "bot-account" ? botAccount(discord) : null;
}

// Why a voice has no account, in the words a refusal carries, which closes them with its own full stop: a
// person's own account for its voices, the platform's terms for an account made for the agent, and no platform
// for the rest. The bot account always has one, since the road runs only where its token is set.
export function voiceMissing(voice: ChatVoice): string {
  if (isPersonVoice(voice)) {
    return `${voice} is a person's own account, which speaks through that person's messenger account on their node`;
  }

  if (voice === "own-account") {
    return discordPolicy.user_accounts.replace(/\.$/, "");
  }

  return `Discord has no ${voice} account`;
}
