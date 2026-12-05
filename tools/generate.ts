// Generates the two clients of this repository's own API from its one OpenAPI document, `docs/openapi.json`:
// the service's Rust client of the gateway (`src/seam.rs`) and the gateway's TypeScript client of the service
// (`gateway/src/seam.ts`). The document is the contract; the clients carry the routes and the error shape it
// states and nothing else.
//
// Run from the repository root: `bun tools/generate.ts`.

import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

const root = dirname(import.meta.dir);
const header = (file: string) =>
  `// Generated from \`docs/openapi.json\` by \`tools/generate.ts\`. Do not edit by hand: change the document and run\n// \`bun tools/generate.ts\`.\n//\n// ${file}\n`;

interface Operation {
  name: string;
  method: string;
  path: string;
  answer: string;
  request: string | null;
  key: string | null;
  optional: boolean;
  refusal: boolean;
}

interface Call {
  language: "rust" | "typescript";
  name: string;
  answer?: string;
  request?: string;
  key?: string;
  optional?: boolean;
  refusal?: boolean;
}

const document = JSON.parse(readFileSync(join(root, "docs/openapi.json"), "utf8")) as {
  paths: Record<string, Record<string, { "x-call"?: Call }>>;
};

function operations(language: Call["language"]): Operation[] {
  const found: Operation[] = [];

  for (const [path, methods] of Object.entries(document.paths)) {
    for (const [method, operation] of Object.entries(methods)) {
      const call = operation["x-call"];

      if (call === undefined || call.language !== language) {
        continue;
      }

      found.push({
        name: call.name,
        method: method.toUpperCase(),
        path,
        answer: call.answer ?? "void",
        request: call.request ?? null,
        key: call.key ?? null,
        optional: call.optional === true,
        refusal: call.refusal === true,
      });
    }
  }

  return found;
}

function rustMethod(operation: Operation): string {
  const path = operation.path.replaceAll("{roomId}", "{room_id}").replaceAll("{personId}", "{person_id}");

  if (operation.name === "health") {
    return `  /// Whether the gateway is ready, and where it is not, why.
  pub async fn health(&self) -> Result<${operation.answer}, GatewayFailure> {
    self.call(Method::${operation.method}, "${path}", None::<&()>).await
  }
`;
  }

  if (operation.name === "send") {
    return `  /// One send, of a kind the provider declares.
  pub async fn send(&self, body: &${operation.request}) -> Result<${operation.answer}, GatewayFailure> {
    self.call(Method::${operation.method}, "${path}", Some(body)).await
  }
`;
  }

  if (operation.name === "room") {
    return `  /// One room as the gateway knows it; the caller reads a 404 as a room this provider does not own.
  pub async fn room(&self, room_id: i64) -> Result<${operation.answer}, GatewayFailure> {
    self.call(Method::${operation.method}, &format!("${path}"), None::<&()>).await
  }
`;
  }

  if (operation.name === "members") {
    return `  /// A room's members as the gateway lists them; the caller reads a 404 as members not held, for its reason.
  pub async fn members(&self, room_id: i64) -> Result<${operation.answer}, GatewayFailure> {
    self.call(Method::${operation.method}, &format!("${path}"), None::<&()>).await
  }
`;
  }

  if (operation.name === "privateRoom") {
    return `  /// The room to speak into to reach a person unprompted, their one-to-one with the bot account, or null.
  pub async fn private_room(&self, person_id: i64) -> Result<${operation.answer}, GatewayFailure> {
    self.call(Method::${operation.method}, &format!("${path}"), None::<&()>).await
  }
`;
  }

  if (operation.name === "ownerAccount") {
    return `  /// Whether the gateway has confirmed the owner's account, and where it has not, why.
  pub async fn owner_account(&self) -> Result<${operation.answer}, GatewayFailure> {
    self.call(Method::${operation.method}, "${path}", None::<&()>).await
  }
`;
  }

  if (operation.name === "hearing") {
    return `  /// What the bot account's socket hears beside messages: typing, and presence.
  pub async fn hearing(&self) -> Result<${operation.answer}, GatewayFailure> {
    self.call(Method::${operation.method}, "${path}", None::<&()>).await
  }
`;
  }

  if (operation.name === "roomChannel") {
    return `  /// The channel a room's number stands for, whose person road's own one-to-one it is where it is one, and
  /// the platform's own id of the message number the call named, where the store holds one.
  pub async fn room_channel(
    &self,
    room_id: i64,
    message_id: Option<i64>,
  ) -> Result<${operation.answer}, GatewayFailure> {
    let route = match message_id {
      Some(message_id) => format!("/rooms/{room_id}/channel?messageId={message_id}"),
      None => format!("/rooms/{room_id}/channel"),
    };

    self.call(Method::${operation.method}, &route, None::<&()>).await
  }
`;
  }

  if (operation.name === "people") {
    return `  /// The numbers of the Discord accounts the call names, and the accounts behind the numbers it names.
  pub async fn people(&self, body: &${operation.request}) -> Result<${operation.answer}, GatewayFailure> {
    self.call(Method::${operation.method}, "${path}", Some(body)).await
  }
`;
  }

  if (operation.name === "personRooms") {
    return `  /// The rooms of a person's own account numbered: each one-to-one beside the person it is private to, and each
  /// guild channel beside whether the bot account reads it.
  pub async fn person_rooms(
    &self,
    body: &${operation.request},
  ) -> Result<${operation.answer}, GatewayFailure> {
    self.call(Method::${operation.method}, "${path}", Some(body)).await
  }
`;
  }

  if (operation.name === "personSend") {
    return `  /// A line that went out through a person's own account: written down as one this provider sent, with the
  /// account it went out in and the mark it went behind, and answered with the number the message is numbered
  /// under.
  pub async fn person_send(
    &self,
    body: &${operation.request},
  ) -> Result<${operation.answer}, GatewayFailure> {
    self.call(Method::${operation.method}, "${path}", Some(body)).await
  }
`;
  }

  if (operation.name === "personHeard") {
    return `  /// A line read through a person's own account: its room and its writer numbered, and the line handed over
  /// naming the account, unless it is one this provider sent or one handed over before.
  pub async fn person_heard(
    &self,
    body: &${operation.request},
  ) -> Result<${operation.answer}, GatewayFailure> {
    self.call(Method::${operation.method}, "${path}", Some(body)).await
  }
`;
  }

  throw new Error(`No Rust client template for ${operation.name}, from docs/openapi.json.`);
}

function rust(): string {
  const methods = operations("rust").map(rustMethod).join("\n");

  return `${header("The service's client of the gateway: the loopback routes the gateway serves in docs/api.md.")}
use std::fmt;

use bmo_chat::{ChatHealth, ChatMembers, ChatSendRequest, ChatSent, ProviderPrivateRoom, ProviderRoom};
use reqwest::{Client, Method};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::hearing::Hearing;
use crate::people::{
  PeopleAnswer, PeopleAsk, PersonHeard, PersonHeardAnswer, PersonRoomsAnswer, PersonRoomsAsk, PersonSend,
  PersonSendAnswer, RoomChannel,
};

/// The gateway at its loopback port, behind the route token.
#[derive(Clone)]
pub struct Gateway {
  base: String,
  token: String,
  client: Client,
}

/// Why a call on the gateway was not answered with success.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GatewayFailure {
  /// The gateway answered, and not with success; the body is the error shape where it carried one.
  Answered { status: u16, body: Vec<u8> },
  /// The call did not reach a listener, or its answer could not be read.
  Transport(String),
}

impl fmt::Display for GatewayFailure {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Answered { status, body } => {
        write!(f, "the gateway answered {status}: {}", String::from_utf8_lossy(body))
      }
      Self::Transport(why) => f.write_str(why),
    }
  }
}

impl std::error::Error for GatewayFailure {}

impl Gateway {
  pub fn new(port: u16, token: impl Into<String>) -> Self {
    let base = format!("http://127.0.0.1:{port}");
    // The road is the base's (bmo-app-sdk's docs/transport.md): the gateway's socket where one
    // answers beside the port of its address on this machine, the address itself everywhere else.
    let client = bmo_app_transport::apply(Client::builder().no_proxy(), &base)
      .build()
      .expect("a client with no TLS and no proxy always builds");

    Self {
      base,
      token: token.into(),
      client,
    }
  }

  /// The answer of one call, read as the shape it carries. A call the gateway did not answer with success is
  /// the failure, with the status and the body it answered with.
  async fn call<T: DeserializeOwned>(
    &self,
    method: Method,
    route: &str,
    body: Option<&impl Serialize>,
  ) -> Result<T, GatewayFailure> {
    let mut request = self.client.request(method, format!("{}{route}", self.base)).bearer_auth(&self.token);

    if let Some(body) = body {
      request = request.json(body);
    }

    let answer = request
      .send()
      .await
      .map_err(|why| GatewayFailure::Transport(format!("the gateway does not answer: {why}")))?;
    let status = answer.status();
    let bytes = answer
      .bytes()
      .await
      .map_err(|why| GatewayFailure::Transport(format!("the gateway's answer could not be read: {why}")))?;

    if !status.is_success() {
      return Err(GatewayFailure::Answered {
        status: status.as_u16(),
        body: bytes.to_vec(),
      });
    }

    serde_json::from_slice(&bytes).map_err(|why| {
      GatewayFailure::Transport(format!(
        "the gateway answered {status} in a shape this route does not take: {why}"
      ))
    })
  }

${methods}}
`;
}

// The one gateway route of the given name, which the TypeScript client must carry.
function typescriptRoute(name: string): Operation {
  const found = operations("typescript").find((operation) => operation.name === name);

  if (found === undefined) {
    throw new Error(`docs/openapi.json names no ${name} route.`);
  }

  return found;
}

function typescript(): string {
  const handOver = typescriptRoute("handOver");
  const typingMarked = typescriptRoute("typingMarked");
  const presenceChanged = typescriptRoute("presenceChanged");

  return `${header("The gateway's client of the service: the routes the service serves the gateway in docs/api.md.")}
import { routeToken, servicePort } from "./settings";

import type { ${handOver.request}, ${presenceChanged.request}, ${typingMarked.request} } from "./chat";

// A hand-over or a presence change is offered again only while nothing listens, this often, until the service
// is reached.
const offerEveryMs = 2_000;

// Why the service did not take a call: the error shape it answered with.
export class SeamError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
  ) {
    super(message);
    this.name = "SeamError";
  }
}

function refusedConnection(error: unknown): boolean {
  return typeof error === "object" && error !== null && "code" in error && error.code === "ConnectionRefused";
}

function readError(body: string, status: number): SeamError {
  try {
    const answer: unknown = JSON.parse(body);

    if (typeof answer === "object" && answer !== null && "code" in answer && "error" in answer) {
      const { code, error } = answer as { code: unknown; error: unknown };

      if (typeof code === "string" && typeof error === "string") {
        return new SeamError(status, code, error);
      }
    }
  } catch {
    // Not every answer carries JSON; the sentence below says what was answered.
  }

  return new SeamError(status, "failed", \`The service answered \${status}.\`);
}

export class Service {
  constructor(
    private readonly base: string = \`http://127.0.0.1:\${servicePort()}\`,
    private readonly token: string = routeToken(),
  ) {}

  // One call, answered with the body the service answered with, however long that takes; a failure answer is
  // the error shape it carried.
  private async call(method: string, path: string, body: unknown): Promise<string> {
    const answer = await fetch(\`\${this.base}\${path}\`, {
      method,
      headers: { authorization: \`Bearer \${this.token}\`, "content-type": "application/json" },
      body: JSON.stringify(body),
      timeout: false,
    });
    const read = await answer.text();

    if (!answer.ok) {
      throw readError(read, answer.status);
    }

    return read;
  }

  // One call offered again while nothing listens at the service, until it is reached.
  private async offered(method: string, path: string, body: unknown): Promise<string> {
    for (;;) {
      try {
        return await this.call(method, path, body);
      } catch (error) {
        if (!refusedConnection(error)) {
          throw error;
        }

        await Bun.sleep(offerEveryMs);
      }
    }
  }

  // One message handed over, answered as the receiving side holds it after it; a line read through a person's
  // own account names that account.
  async handOver(roomId: number, messageId: number, message: ${handOver.request}, accountId: number | null = null): Promise<${handOver.answer}> {
    const through = accountId === null ? "" : \`?accountId=\${accountId}\`;

    return JSON.parse(await this.offered("${handOver.method}", \`/rooms/\${roomId}/messages/\${messageId}\${through}\`, message)) as ${handOver.answer};
  }

  // One typing mark, offered once: a mark offered late tells one that has already ended.
  async typingMarked(mark: ${typingMarked.request}): Promise<void> {
    await this.call("${typingMarked.method}", "${typingMarked.path}", mark);
  }

  // People's presence, each beside the rooms they stand in.
  async presenceChanged(change: ${presenceChanged.request}): Promise<void> {
    await this.offered("${presenceChanged.method}", "${presenceChanged.path}", change);
  }
}
`;
}

writeFileSync(join(root, "src/seam.rs"), rust());
writeFileSync(join(root, "gateway/src/seam.ts"), typescript());
console.log("generated src/seam.rs and gateway/src/seam.ts from docs/openapi.json");
