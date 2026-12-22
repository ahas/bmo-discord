# A person's own account

Every person speaks on Discord in their own account, connected from their own node. The deployment's own account is
the bot's, whose socket reads every room it is in (`docs/discord.md`, 「The socket」). Every person's own account, the
platform administrator's as anyone's, is reached the one same way: through the node their messenger account names,
by a program the service carries there, a run for each call and a resident that reads the account. No person is set
apart by a setting, and the provider holds no person's token of its own. This document states that road; the routes
and the configuration it stands on are `docs/boundary-api.md`. Discord's terms forbid automating a user account, and
what that means for an account run here is 「Whose decision it is」.

```mermaid
flowchart LR
  R[the receiving side] -->|send, start, contacts, rooms with messengerAccount| S[the service]
  S -->|reads users/account/discord-sign-in| E[the person's secret space]
  S -->|target, runs, file| N[the node service]
  N -->|hub| P[discord-person on the person's node]
  P -->|HTTPS as the person's account| D[Discord's REST API]
  P -->|starts| Q[the resident]
  Q -->|socket as the person's account| D
  S -->|numbers, and the account it speaks through| G[the gateway]
```

## Which calls take it

- **The provider attaches people's accounts where the person road is configured** (bmo-chat's
  `docs/contract.md`, "The account a call is for"). A call that carries a person's messenger account,
  `messengerAccount`, acts in that person's account and in no other: a send of words in their voice, a listing
  of the people they can write to, a listing of the rooms they are in, and a one-to-one started for them. A call
  that carries none is the deployment's own account's, the bot's, and a send in a person's voice that carries none
  is refused `account-unavailable` with the policy's `messenger_unnamed`, whoever the account it names: no other
  account speaks in that person's place. Where the road is not configured the provider attaches none, bmo-chat
  refuses a call that carries one before the provider is asked, and the two person voices are inactive.
- **Who may act through a messenger account is not the provider's to decide.** The caller hands only the
  messenger account the person set (bmo-chat's `docs/contract.md`, "The account a call is for"), and who may
  reach what is judged above the provider, on the account service's relations of organisation, user and owner.
  The provider acts in the account the call hands it and keeps no access rule of its own, for an administrator
  or anyone.
- **A person's Discord account is reached through a node of theirs alone.** The provider declares `accountWays`
  `node`, so a person's messenger account names the node it connects from, and the console offers that way
  alone. A call that hands `own` instead, or a node account that names no node, is refused `platform` with the
  policy's `person_node`, and nothing is tried.
- **A node is never stood in for.** Every call runs on the node the messenger account names, never on another
  node of the person's and never in the bot's account; a call that cannot run there fails saying
  why. The node service answers a run on a node whose resident program is not attached, or on a node reached
  over its own login alone, with its own refusal, which the call passes on.
- **A send says whether anything may have gone out.** One stopped before the run (the gateway not reached for
  the room, the node not reached or the program or a file not laid on it) is refused `not-ready`, the reason
  written to the service's log. A run that fails or ends without an answer may have written, so the send is a
  failure and no refusal. What the person settles is refused `platform` in the run's words.
- **What a person's account does:** a send of words (`text`), a picture with its words (`photo`), several
  pictures with their words in one message (`album`, declared while the road stands) and any other file, a video,
  a sound or a document (`document`) — in the person's own voice (`human-reader`) or the agent's behind its prefix
  (`human-avatar`) — aimed at a message where the send names one; the people they can write to, listed; and a
  one-to-one with one of them started, the one they already have where Discord names it. Every other send kind is
  refused `platform` with the policy's `person_verb`: a sticker, a reaction, a pin, an edit and the typing state.
  An account that is not the application's sends embeds and stickers only as the application's own, and a
  reaction or a pin carries no mark of whose it is; the typing state would cost a run on the node for a mark that
  lapses in ten seconds. The deployment's own account sends no album, refused `platform` with the policy's
  `bot_album`.
- **What a person's account sends as files** (「What a run does」): every file goes as an attachment of the one
  message its words go in, never as an embed. A picture given by its web address is fetched by the service, named
  by the last part of the address with the extension its content type names where that part has none; an
  album's picture given inline keeps its name; a document keeps its file name. Each file is held to the dialect's
  `file_bytes` by the judge the deployment's own document is held to, before anything is laid on the node, and
  refused naming its kind, name and size. An album's picture that does not come is answered in `missed`; an album
  none of whose pictures came is refused `no-picture-sent`, and one with more pictures than the dialect's
  `album_photos` is refused `platform` before any is fetched. In `human-avatar` a file with no words carries the
  agent's mark alone, so its echo is known as the agent's line. What a person's account
  is told in its one-to-ones is read as 「Reading」 states.
- **Nothing of the person's account is asked before it is called on.** The road confirms an account by the call
  it is made for, and never on its own: no standing check runs for every person, since that would put a call on
  Discord, and on that person's machine, for an account that may be needed once a month.

## Whose decision it is

- **Discord's terms forbid automating a user account and can end the account for it** (`policy/discord.toml`, the
  words the `own-account` mode answers with). A person's account, the administrator's as anyone's, stands only where
  that person set their own sign-in on their own node, and it is their own account that a refusal or a sanction
  would fall on. No setting, no agent and no other person stands a road up on an account that is not theirs, and the
  provider holds no account nobody claimed.
- **The person's own words are the point.** `human-reader` through a person's road is that person typing as
  themselves on the other end; what the agent says through their account goes behind the agent's own mark.

## The program on the node

- **One program, carried by the service.** The person's side is the repository's binary `discord-person`, built
  for each system a node runs, Windows and Linux on x64, and kept in the release's `person/` folder.
- **Where it stands:** a folder of its own in the node's user profile, `bmo-discord` under the local application
  data on Windows and under `~/.local/share` on Linux, holding the program and one folder for each account. Each
  call first asks the node for that folder and the SHA-256 of the program standing there, and lays the service's
  own through the node service's file transfer where it differs, so a new release is carried on its first call.
  The shell a node's target names says its system.
- **Each call is one run** of the program through the node service's run route. The run is handed the call in
  its environment as base64-encoded JSON: the act, the person's sign-in, the REST and socket addresses, and the
  client name. It ends with one base64 JSON line on its output, also written to `answer.json` in the account's
  folder, read back by a download where the node cut the output short. The run always exits 0.
- **One run at a time for an account:** the service holds a lock for each account while its run goes, and paces
  the writes through it.
- **What the account's folder keeps:** the files a write attaches, in `outbox/` until that write is done, the
  session (`session.json`, the token Discord answered the sign-in with,
  beside a digest of the sign-in it is for), a sign-in held up (`held.json`), the resident's state, the stamp of
  the last pump, the resident's settings with the channels to read, the rooms the resident learnt (`rooms.json`),
  and the lines read and not yet let go (`heard/`). Nothing of it leaves the node.

## The credential

- **The sign-in is the person's Discord login.** The provider declares `signIn` (bmo-chat's `docs/contract.md`):
  the secret `discord-sign-in` in the person's own secret space, with the fields `login` (the e-mail address or
  telephone number the account signs in with), `password`, and `code`, the code Discord asks for where the
  account has two-factor sign-in. The console's messenger account screen asks them beside the node. The service
  reads the secret for each call from `users/<account>/discord-sign-in` under `BMO_DISCORD_PEOPLE_SECRETS` and
  hands it to the run alone. A secret that cannot be read is refused with `sign_in_unreadable`, one with no login
  or password with `sign_in_missing`; neither asks Discord anything. A `token` field, where a secret holds one,
  stands for the whole sign-in.
- **The run signs the account in on the person's node,** through Discord's own client sign-in: `POST /auth/login`
  with the login and password, then `POST /auth/mfa/totp` or `/auth/mfa/sms` with the code where Discord asks one.
  An account whose second step is a text message alone is sent its code (`code_sent`); an authenticator account
  is asked for its code (`code_needed`). The token Discord answers with is kept in the account's folder and
  reused until Discord refuses it or the sign-in changes; a refused token of a kept session signs the account in
  once again for the same call.
- **A sign-in Discord will not take now is held,** so no run asks it again in vain: a wrong login, a wrong or
  missing code, until the sign-in changes; a sign-in from a new place, until the person approves it in Discord's
  mail or ten minutes pass; a captcha or another refusal, for an hour. Every refusal answers in Discord's own
  words. A rate limit fails with the seconds Discord asked for, and a sign-in rate-limited is held for them;
  where Discord named none, the call fails saying so (`rate_limited_unnamed`) and the sign-in is held for the
  policy's `rate_limit_hold_seconds`.

## What a run does

- **Files:** the service lays each file in the account's `outbox` folder through the node service's file
  transfer, under a name it makes, never the sender's; the place step makes the folder. The run sends them the
  way Discord's own client uploads: `POST /channels/{channel}/attachments` announces each file by index, shown
  name and size, each file's bytes are put to the signed upload address Discord answers for its index, carrying
  no token and an empty content type, and the message names every uploaded file in `attachments`. The outbox is
  emptied after the write, whatever came of it. A message or file Discord finds too large (413, or its code 40005
  or 50045) is refused with the policy's `files_too_large`, naming every file with its kind and size.
- **Words:** `POST /channels/{channel}/messages` with the content, behind the agent's prefix where the voice is
  the avatar's, and a message reference where the send names one — `fail_if_not_exists` off, so an answer is not
  refused whole because the message it points at was taken down. Discord's answer carries the message it made: its
  id and its author id come back with the run's answer, the service hands both to the gateway, and the number the
  send is answered with is the one this provider gives that message (`docs/api.md`, 「A person's account」).
- **The people a person can write to:** `GET /users/@me/relationships` for the friends the account has, and
  `GET /users/@me/channels` for the one-to-one channels it stands in. The two are merged into one list, each
  person once, by their Discord account: named by the friend note the person gave them, else their global name,
  else their username, else the unknown-sender name in the language pack, and with the room where the account
  already has a channel with them. Nobody the account has neither a friendship nor a channel with is listed.
- **A one-to-one:** the channel the account already has with the person is taken from
  `GET /users/@me/channels`, and only where none stands is one opened by `POST /users/@me/channels` naming the
  recipient alone, with no line. Discord refuses a channel with an account the person cannot write to, and its
  own words are the answer.

## The pace of an account

- **Writes are paced per account, in the service** — the calls go from the person's node, but the service is
  what starts them: no write for an account begins sooner than `write_gap_ms` after that account's last ended,
  and no more than `writes_per_minute` of them run in a rolling minute (`people` in `policy/discord.toml`). A
  call that would break the gap waits for it under the account's lock rather than being refused. A listing and
  a start that finds the channel already open write nothing and keep no gap.
- **The provider's own calls are untouched:** the bot account's socket stands as `docs/discord.md` states it, and
  a person's calls do not wait on it.

## Numbers

- **The gateway holds every number, the person road's among them** (`docs/discord.md`, 「Numbering」). The
  service which makes the person's calls has no store of its own: it asks the gateway for the number of a
  Discord account, the account behind a number, the channel behind a room, and a room for a person's own
  one-to-one, over the seam (`docs/boundary-api.md`, 「The gateway's routes, called by the service」). One
  authority numbers a provider's rooms, people and messages, whichever road came to it first.
- **People keep the provider's numbers.** A Discord account id names the same person in every account, so a
  person a listing answers is numbered in the people space as the socket numbers everyone, and a contact's id is
  that number. A start names its other party by it.
- **A room the provider numbered keeps its number.** A channel's id is the same in every account that is in it,
  so a person's send into a room the bot's socket reads goes to that channel as the person. Discord refuses it
  where their account is not in the channel, and its words are the answer.
- **A person's one-to-one is a room of its own.** A one-to-one started for a person, or named by their listing,
  is numbered under the native id `person:<account>:<channel id>` the first time, and titled by the other
  party's name. It is a one-to-one private to that person's number, answered in the voices `human-reader` and
  `human-avatar` alone: the bot account is not in the channel, so it neither reads it nor speaks in it, and a
  send into it that carries no messenger account, or another account's, is refused `platform` with the policy's
  `person_room`. The gateway refuses its own send route for such a room the same way, whoever the voice.
- **A one-to-one written down again keeps what stands:** an empty title leaves the title it has, and a person
  with no number leaves the number it is private to.
- **A contact's room** is the person's one-to-one with that person where the store has numbered one for that
  account, else null.

## What comes back down the socket

- **What a person's account wrote in a room the bot reads comes back like anybody's,** under that person's
  number, in the voice the socket delivers in. It is that person's own words unless it began with a mark the
  provider has learnt — in which case it is the agent's line, handed over under the room's `identity` in the
  `human-avatar` mode with the tag left on (`docs/discord.md`, 「A person's voices」).
- **The gateway is told, with each line, whose account it went out in.** The service hands the gateway the
  message Discord made, the voice it went in, the account id that message names as its author, and the mark an
  agent's line went behind: the gateway numbers the message, marks it as one this provider sent, writes the
  account down as one the road speaks through and learns the mark (`docs/api.md`, 「A person's account」). A
  line is read as the agent's only where its author is an account the provider itself sends through and it
  carries a learnt mark, so a person typing a mark of their own accord is not mistaken for the agent any more
  than a stranger is, and a person's own words are never filed as the agent's.
- **The word reaches the gateway after the line, not before it.** The socket can bring an account's first agent
  line back before the service has had the call's answer to hand on, and that one line is filed as its author's
  own words, the call being made from another machine. The account and its mark stand
  from then on, through a restart, so it is one line of one account, once.
- **What a person's account wrote in one of its own one-to-ones comes back on its resident's socket**
  (「Reading」): a line the road sent is known by the mark the send left and is not handed again.

## Reading

- **The service reads every account the receiving side asks for.** Every `accounts_every_seconds` it pages
  `GET /accounts?via=discord` and keeps one pump going for each account on a node; an account gone or moved to
  another node has its pump stopped and its resident told to stand down. The rooms the listing marks `read` are
  turned into their channels through the gateway (`GET /rooms/{roomId}/channel`, asked once a room), and each
  pump names those channels to the resident.
- **A pump is a run of the program with the act `pump`.** It signs the account in where the folder holds no
  session, lets go of the lines the service named as taken, writes the channels to read into the resident's
  settings, starts the resident where none of its own program beats (its state names the program's SHA-256; one of
  another release still beating is ended first, by the policy's `resident_end_*` command), and waits up to
  `pump_wait_seconds` for lines, answering at most `pump_lines` of them with the resident's state.
- **The resident** is the same program started again so it outlives the run: as a transient user unit on Linux
  (`systemd-run --user`, else `setsid`) and as a process WMI creates on Windows. It holds Discord's socket as
  the account with the kept session. It learns the account's one-to-ones, its group conversations and its guilds' text and announcement
  channels from `READY`, `GUILD_CREATE`, `GUILD_DELETE` and the channel events, writes them into `rooms.json`,
  and asks the socket for every guild it is in (opcode 37, `subscribe_batch` guilds a frame), since a guild past
  Discord's large threshold sends a user account its lines only once asked. It lays into `heard/` whole every
  line said or changed in a one-to-one, every line the account itself says in a guild channel or a group
  conversation, and every line said in either where the last pump named its channel, re-reading the settings at each beat. It writes its beat every
  `beat_every_seconds` and stands down when told to, when another resident took its place, or after
  `unpumped_seconds` with no pump; once another resident took the folder over, its beat no longer writes the
  state. A socket Discord closes for authentication drops the session, so the next pump
  signs in again.
- **Each line goes through the gateway:** `POST /person-heard` numbers the room, numbers the writer and the
  message, and hands the line over in `human-reader`, or in the voice the store holds the road sent it in, naming
  the account (`?accountId=` on the hand-over, which the service passes to the receiving side). A one-to-one's
  room is numbered under `person:<account>:<channel>`, private to the other party and titled by their global
  name, else their username; a one-to-one with no party but the account is dropped, its channel named in the
  gateway's log. A group conversation's is numbered under the same, private to nobody and titled by its name;
  where Discord gives it none, the resident titles it by its people's global names, else usernames, joined by
  commas. A guild channel's room is the channel's own, numbered
  under its bare id as the bot's socket numbers it, titled by the channel's name, with the account's number as
  its identity. A room whose lines carried no title answers none; the bot account is not asked for it. A guild channel the bot account reads itself (it is in the channel's guild as its own socket
  last said, and Discord shows it the channel, asked once every ten minutes; a guild the socket says it is not
  in settles it with no call) is the bot's socket's, and the line is left. A line handed
  before is handed once. A line the gateway took is let go with the next pump, so a line is lost to neither a
  failed hand-over nor a restart.
- **History before the resident started is not walked.**
- **The rooms a person's account is in are listed** (`roomList`, while the road stands): a run with the act
  `rooms` answers `rooms.json` as the resident last wrote it, failing with the policy's `rooms_unknown` before it
  first connected, and the gateway numbers each room (`POST /person-rooms`). A guild channel the bot does not
  read is answered in the person's voices alone with no identity, and the gateway's own send route refuses it;
  one the bot reads is answered as the room itself is answered. The deployment's own account lists no rooms.
  A room added from the list is what the receiving side marks `read`, which is what puts its channel in the
  pumps.

## Standing up the road

The road stands on a provider the receiving side lists as one of its roads — that side's own configuration naming
this service's address and the bearer its routes take (`docs/boundary-api.md`, 「Configuration」) — and on the node
service, which a caller reaches only as itself and only for the nodes a person owns. Each deployment stands it up
itself, before the release goes live, by `bmo-discord node-caller` (the `node-caller` step of `testbed.toml`), each
part only where it is missing, so a value set by hand stays:

1. A caller token for this provider, `env/discord-node.token` under the data root, the install's token
   `discord.node-caller`: `sk-bmo-` followed by 64 random hex digits, whether the install or this step made it; a
   token made without the prefix keeps working.
2. The caller's declaration in the node service's callers' folder, `env/node-callers/discord.toml`, naming that
   token file and `personal_nodes`. The node service adds a newly declared caller once to every personal node it
   lists, and every personal node that joins later names it (the node service's `docs/nodes.md`, 「A node's
   callers」); a declaration newly laid restarts the node service where it runs, so it takes it up at once.
3. This provider's env file given the node address read off the node service's configuration, the token file and
   the people's secret space; the release then restarts with them.
4. Each person's messenger account set in the console: the node, and the account's login, password and code.
   The administrator's own account is set the same way as anyone's, on their own node.

The caller token is rotated by `bmo install --rotate discord.node-caller`, which writes a new one over the file and
restarts this provider; the provider reads the file again for every call. The node service reads its callers'
tokens once, at its start, so it takes the new one up at its restart: `systemctl --user restart bmo-node.service`.

Where any of the first three is missing the provider attaches no person's account, and a call carrying one is
refused as bmo-chat refuses it; the bot account is untouched. The node program's tests
aside, `tests/node_caller.rs` holds the readying.

## Tests

The declaration tests hold the person road's declaration and its sign-in fields. The people tests, against a
stand-in node service and gateway, hold the calls going to the node the account names, the refusals before a
call, pictures, an album with a picture missed or too long, and a file laid in the outbox and attached to one write, a file
past the limit refused by its name and size, the program laid where it differs, an answer read back from the folder, the reading of an account the
receiving side lists with its lines handed to the gateway and let go with the next pump and the channels of its
rooms asked read named to the resident, a person's rooms listed and numbered, and a hand-over naming the account
it was read through. The program's tests, against a stand-in Discord, hold the REST calls, files uploaded and attached to one message
and let go of, a message too large refused naming its files, the sign-in
with a session kept, a code asked for, sent and taken, a captcha and a wrong password held or told, a refused
session signed in once again, a pump, a room listing and a stop in the account's folder. The resident's tests,
against a stand-in of Discord's socket, hold which lines it lays, the rooms it writes down and the guilds it asks
for. The gateway's people tests hold the numbering of a person's rooms and lines, a line read through a person's
account handed over once naming it, the road's own line kept back, and a guild channel's line handed over in the
channel's own room only where the bot does not read it.
