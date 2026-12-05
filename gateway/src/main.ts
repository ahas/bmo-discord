// The gateway process (docs/boundary-api.md): it holds the Discord accounts' sockets, answers the service's
// routes on the loopback, and hands what its rooms say to the service. Only the service calls it.

import packageFile from "../package.json";

import { holdChatMachine } from "./machine";
import { roomMembers } from "./members";
import { discordProvider } from "./provider";
import { Refusal } from "./chat";
import { standSocketBeside } from "./road";
import { Service } from "./seam";
import { dataFolder, gatewayPort, routeToken } from "./settings";
import { Store } from "./store";

// The version the gateway's health answers: the set's version the testbed hands the process as
// `BMO_VERSION`, else the package's placeholder (bmo-chat's docs/conventions.md, 「Versions」).
const version = process.env.BMO_VERSION || packageFile.version;

import type { ChatSendRequest } from "./chat";
import type { HeardLine, PersonHeard, PersonRoomAsk, PersonSend } from "./provider";
import type { KeptMessage } from "./store";

const token = routeToken();
const service = new Service();
const store = new Store(dataFolder(), async (kept: KeptMessage) => {
  await service.handOver(kept.chatId, kept.messageId, kept.message);
});

holdChatMachine({ archive: store });

// An answer in the protocol's error shape.
function failure(status: number, code: string, error: string): Response {
  return Response.json({ code, error }, { status });
}

async function bodyOf(request: Request): Promise<Record<string, unknown> | null> {
  try {
    const body: unknown = await request.json();

    return typeof body === "object" && body !== null && !Array.isArray(body) ? (body as Record<string, unknown>) : null;
  } catch {
    return null;
  }
}

// The room number a room path names, `tail` after it, or null where the path names none.
function roomIdOf(path: string, tail = ""): number | null {
  const match = new RegExp(`^/rooms/(-?\\d+)${tail}$`).exec(path);
  const roomId = match?.[1] === undefined ? Number.NaN : Number(match[1]);

  return Number.isSafeInteger(roomId) ? roomId : null;
}

// The person number a person's private-room path names, or null where the path names none.
function privateRoomPersonOf(path: string): number | null {
  const match = /^\/people\/(-?\d+)\/private-room$/.exec(path);
  const person = match?.[1] === undefined ? Number.NaN : Number(match[1]);

  return Number.isSafeInteger(person) ? person : null;
}

// A whole number a body names, within what a number holds exactly.
function isNumber(value: unknown): value is number {
  return typeof value === "number" && Number.isSafeInteger(value);
}

// Text a body names, or nothing at all: a string, a null, or the key left out.
function isTextOrNone(value: unknown): value is string | null | undefined {
  return value === undefined || value === null || typeof value === "string";
}

// The list of text a body names, or null where it names no list of text.
function textListOf(value: unknown): string[] | null {
  return Array.isArray(value) && value.every((one) => typeof one === "string") ? (value as string[]) : null;
}

// The list of whole numbers a body names, or null where it names no list of whole numbers.
function numberListOf(value: unknown): number[] | null {
  return Array.isArray(value) && value.every((one) => isNumber(one)) ? (value as number[]) : null;
}

// The one-to-ones a body names, each with its channel, the account it is with and its title, or null where it
// names anything else.
function roomListOf(value: unknown): PersonRoomAsk[] | null {
  if (!Array.isArray(value)) {
    return null;
  }

  const rooms: PersonRoomAsk[] = [];

  for (const one of value) {
    if (one === null || typeof one !== "object") {
      return null;
    }

    const { channel, user, title, guild } = one as Partial<PersonRoomAsk>;

    if (typeof channel !== "string" || typeof user !== "string" || typeof title !== "string" || !isTextOrNone(guild)) {
      return null;
    }

    rooms.push({ channel, user, title, guild: guild ?? null });
  }

  return rooms;
}

// The accounts to number and the numbers to read back, as `POST /people` takes them, or null where the body
// names anything else. Either list may be empty (docs/api.md, 「A person's account」).
function peopleAskOf(body: Record<string, unknown> | null): { users: string[]; numbers: number[] } | null {
  if (body === null) {
    return null;
  }

  const { users, numbers } = body;
  const namedUsers = textListOf(users);
  const namedNumbers = numberListOf(numbers);

  return namedUsers === null || namedNumbers === null ? null : { users: namedUsers, numbers: namedNumbers };
}

// The one-to-ones of one person's own account, as `POST /person-rooms` takes them, or null where the body names
// anything else.
function personRoomsAskOf(body: Record<string, unknown> | null): { account: number; rooms: PersonRoomAsk[] } | null {
  if (body === null) {
    return null;
  }

  const { account, rooms } = body;
  const namedRooms = roomListOf(rooms);

  return !isNumber(account) || namedRooms === null ? null : { account, rooms: namedRooms };
}

// A line read through a person's own account, as `POST /person-heard` takes it, or null where the body names
// anything else.
function personHeardOf(body: Record<string, unknown> | null): PersonHeard | null {
  if (body === null || !isNumber(body.account)) {
    return null;
  }

  const line = body.line;

  if (typeof line !== "object" || line === null || Array.isArray(line)) {
    return null;
  }

  const { name, kind, message, account, recipients, title } = line as Record<string, unknown>;
  const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);

  if (
    typeof name !== "string"
    || (kind !== "created" && kind !== "edited")
    || !isRecord(message)
    || typeof account !== "string"
    || !Array.isArray(recipients)
    || !recipients.every(isRecord)
    || !isTextOrNone(title)
  ) {
    return null;
  }

  const heard: HeardLine = { name, kind, message, account, recipients, title: title ?? null };

  return { account: body.account, line: heard };
}

// The line that went out through a person's own account, as `POST /person-sends` takes it, or null where the
// body names anything else. The message and the prefix may name nothing at all.
function personSendOf(body: Record<string, unknown> | null): PersonSend | null {
  if (body === null) {
    return null;
  }

  const { roomId, message, voice, account, prefix } = body;

  if (!isNumber(roomId) || !isTextOrNone(message) || typeof voice !== "string" || typeof account !== "string" || !isTextOrNone(prefix)) {
    return null;
  }

  return { roomId, message: message ?? null, voice, account, prefix: prefix ?? null };
}

// A route's answer, with a send the gateway will not perform answered as the protocol's error shape.
async function answered<T>(work: () => Promise<T>): Promise<Response> {
  try {
    return Response.json(await work());
  } catch (error) {
    if (error instanceof Refusal) {
      return failure(error.status, error.code, error.detail);
    }

    throw error;
  }
}

async function answer(request: Request): Promise<Response> {
  if (request.headers.get("authorization") !== `Bearer ${token}`) {
    return failure(401, "unauthorized", "The bearer token is missing or wrong.");
  }

  const path = new URL(request.url).pathname;

  if (request.method === "GET" && path === "/health") {
    return Response.json({ ...discordProvider.health(), version });
  }

  if (request.method === "GET" && path === "/owner-account") {
    const owner = discordProvider.ownerAccount();

    return Response.json({ ready: owner.confirmed, reason: owner.reason, version });
  }

  if (request.method === "GET" && path === "/hearing") {
    return Response.json(discordProvider.hearing());
  }

  const privateRoomOf = request.method === "GET" ? privateRoomPersonOf(path) : null;

  if (privateRoomOf !== null) {
    return Response.json({ roomId: await discordProvider.privateRoom(privateRoomOf) });
  }

  // The channel behind a room's number, read before the plain room path so the number is not taken for a room
  // question of its own.
  const channelOf = request.method === "GET" ? roomIdOf(path, "/channel") : null;

  if (channelOf !== null) {
    const asked = new URL(request.url).searchParams.get("messageId");
    const messageId = asked === null || asked.trim() === "" ? null : Number(asked);

    if (messageId !== null && !Number.isSafeInteger(messageId)) {
      return failure(400, "bad-request", `The message number ${asked} is not a whole number.`);
    }

    const channel = await discordProvider.roomChannel(channelOf, messageId);

    return channel === null
      ? failure(404, "not-found", `Nothing is known of room ${channelOf}.`)
      : Response.json(channel);
  }

  const membersOf = request.method === "GET" ? roomIdOf(path, "/members") : null;

  if (membersOf !== null) {
    const members = await roomMembers(membersOf);

    return "unheld" in members ? failure(404, "not-found", members.unheld) : Response.json(members);
  }

  if (request.method === "GET") {
    const roomId = roomIdOf(path);

    if (roomId !== null) {
      const room = await discordProvider.room(roomId);

      return room === null
        ? failure(404, "not-found", `Nothing is known of room ${roomId}.`)
        : Response.json(room);
    }
  }

  if (request.method === "POST" && path === "/sends") {
    const body = await bodyOf(request);

    if (body === null || typeof body.roomId !== "number" || !Number.isSafeInteger(body.roomId) || typeof body.kind !== "string") {
      return failure(400, "bad-request", "A send names its roomId and its kind.");
    }

    try {
      return Response.json(await discordProvider.send(body as unknown as ChatSendRequest), { status: 201 });
    } catch (error) {
      if (error instanceof Refusal) {
        return failure(error.status, error.code, error.detail);
      }

      throw error;
    }
  }

  // The person road's numbers, which the service asks this gateway for and never keeps of its own
  // accord (docs/api.md, 「A person's account」).
  if (request.method === "POST" && path === "/people") {
    const ask = peopleAskOf(await bodyOf(request));

    if (ask === null) {
      return failure(400, "bad-request", "A people call names its users and its numbers, each a list.");
    }

    return answered(() => discordProvider.people(ask.users, ask.numbers));
  }

  if (request.method === "POST" && path === "/person-rooms") {
    const ask = personRoomsAskOf(await bodyOf(request));

    if (ask === null) {
      return failure(400, "bad-request", "A person's rooms name their account, and each room its channel, its other party and its title.");
    }

    return answered(() => discordProvider.personRooms(ask.account, ask.rooms));
  }

  if (request.method === "POST" && path === "/person-sends") {
    const send = personSendOf(await bodyOf(request));

    if (send === null) {
      return failure(400, "bad-request", "A person's send names its roomId, its message, its voice, its account and its prefix.");
    }

    return answered(() => discordProvider.personSend(send));
  }

  if (request.method === "POST" && path === "/person-heard") {
    const heard = personHeardOf(await bodyOf(request));

    if (heard === null) {
      return failure(400, "bad-request", "A line heard through a person's account names the account, and the line its kind, its message, its account and its recipients.");
    }

    return answered(() => discordProvider.personHeard(heard, service));
  }

  return failure(404, "no-route", `No route at ${request.method} ${path}.`);
}

// One call answered on either road: the routes above, with a throw turned into the failure shape.
async function fetchHandler(request: Request): Promise<Response> {
  try {
    return await answer(request);
  } catch (error) {
    return failure(500, "failed", error instanceof Error ? error.message : String(error));
  }
}

const server = Bun.serve({
  hostname: "127.0.0.1",
  port: gatewayPort(),
  // A call the service makes is held until it is answered, however long the platform takes over it.
  idleTimeout: 0,
  fetch: fetchHandler,
});

// The machine's road beside this port (bmo-app-sdk's docs/transport.md): the same routes answered
// on the socket standing beside it, so the service is answered there within this machine. A road
// that cannot stand leaves the port answering alone.
const road = await standSocketBeside(gatewayPort(), fetchHandler);

discordProvider.start({ archive: store, service });

const configured = discordProvider.configured();

console.log(`discord: gateway listening on ${server.hostname}:${server.port}${configured === null ? "" : ` — ${configured}`}`);

function stop(): void {
  discordProvider.stop();
  void server.stop();
  void road?.stop();
  store.close();
  process.exit(0);
}

process.on("SIGTERM", stop);
process.on("SIGINT", stop);
