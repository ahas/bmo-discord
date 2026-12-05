// The guilds the bot account is in follow its own socket: unknown before a session is ready, the ready's guilds
// after it, a guild created joined, a guild deleted left, and a guild merely unavailable kept.
import { expect, test } from "bun:test";

import { BotGuilds } from "../src/bot_guilds";
import { parseGuildLeft } from "../src/events";

test("the bot account's guilds are known from a ready on and follow joins and leaves", () => {
  const guilds = new BotGuilds();

  expect(guilds.holds("1")).toBeNull();
  guilds.joined("1");
  expect(guilds.holds("1")).toBeNull();

  guilds.started(["1", "2"]);
  expect(guilds.holds("1")).toBe(true);
  expect(guilds.holds("3")).toBe(false);

  guilds.joined("3");
  guilds.left("1");
  expect(guilds.holds("3")).toBe(true);
  expect(guilds.holds("1")).toBe(false);

  guilds.ended();
  expect(guilds.holds("2")).toBeNull();
});

test("a guild deleted is one left, and a guild gone unavailable is not", () => {
  expect(parseGuildLeft({ op: 0, t: "GUILD_DELETE", d: { id: "5" } })).toBe("5");
  expect(parseGuildLeft({ op: 0, t: "GUILD_DELETE", d: { id: "5", unavailable: true } })).toBeNull();
  expect(parseGuildLeft({ op: 0, t: "GUILD_CREATE", d: { id: "5" } })).toBeNull();
});
