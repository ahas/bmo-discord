// The avatar's learnt marks (docs/people.md, 「What comes back down the socket」): the mark of every prefix a send
// through a person's own account carried, the prefix with its trailing whitespace trimmed, kept one a line in the
// data folder so a line of the avatar's is told from that person's own after a restart too.

import { appendFileSync, existsSync, readFileSync } from "node:fs";
import { join } from "node:path";

// A prefix's mark: the prefix without the whitespace it ends in.
export function markOf(prefix: string): string {
  return prefix.trimEnd();
}

export class AvatarMarks {
  private readonly file: string;
  private readonly marks = new Set<string>();

  constructor(folder: string) {
    this.file = join(folder, "avatar-prefixes.txt");

    if (existsSync(this.file)) {
      for (const line of readFileSync(this.file, "utf8").split("\n")) {
        if (line !== "") {
          this.marks.add(line);
        }
      }
    }
  }

  // Learns a send's prefix; a blank one is no mark, and a mark already known is not written again.
  learn(prefix: string): void {
    const mark = markOf(prefix);

    if (mark.trim() === "" || this.marks.has(mark)) {
      return;
    }

    this.marks.add(mark);

    // A mark the file cannot take is still known until the service stops; the send goes on either way.
    try {
      appendFileSync(this.file, `${mark}\n`);
    } catch (why) {
      console.error(`discord: the avatar's mark was not kept in ${this.file}: ${String(why)}`);
    }
  }

  // The longest learnt mark the words begin with, or null where they begin with none.
  leading(words: string): string | null {
    let found: string | null = null;

    for (const mark of this.marks) {
      if (words.startsWith(mark) && (found === null || mark.length > found.length)) {
        found = mark;
      }
    }

    return found;
  }
}
