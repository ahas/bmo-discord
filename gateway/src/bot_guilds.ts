// The guilds the bot account is in, as its own socket tells them: a fresh session's ready names them all, a guild
// created is one joined, and a guild deleted, not merely unavailable, is one left. Before any session was ready the
// guilds are not known.
export class BotGuilds {
  private held: Set<string> | null = null;

  started(guildIds: string[]): void {
    this.held = new Set(guildIds);
  }

  joined(guildId: string): void {
    this.held?.add(guildId);
  }

  left(guildId: string): void {
    this.held?.delete(guildId);
  }

  ended(): void {
    this.held = null;
  }

  // Whether the bot account is in the guild: null where no session has said yet.
  holds(guildId: string): boolean | null {
    return this.held === null ? null : this.held.has(guildId);
  }
}

export const botGuilds = new BotGuilds();
