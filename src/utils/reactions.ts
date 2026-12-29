import type { Reactions } from '../types';

export interface ReactionsApi {
  getReactions: (momentIds: string[]) => Promise<Record<string, Reactions>>;
  setHeart: (momentId: string, on: boolean) => Promise<Reactions>;
  addComment: (momentId: string, body: string) => Promise<Reactions>;
  deleteComment: (commentId: string) => Promise<Reactions>;
}

const MOMENTS_PER_REQUEST = 50;
const NAMES_SHOWN = 3;

export function heartCount(reactions?: Reactions): number {
  return reactions ? reactions.heartNames.length + (reactions.hearted ? 1 : 0) : 0;
}

/** Who gave a heart, for example 「あなた・はなこ・たろう ほか2人」. */
export function heartLine(reactions: Reactions): string {
  const names = [...(reactions.hearted ? ['あなた'] : []), ...reactions.heartNames];
  const more = names.length - NAMES_SHOWN;
  const shown = names.slice(0, NAMES_SHOWN).join('・');
  return more > 0 ? `${shown} ほか${more}人` : shown;
}

/** The hearts and comments on screen, shared by the timeline and the full-screen view. */
export class ReactionStore {
  /** Comments being written, kept when the sheet is closed by accident. */
  readonly drafts = new Map<string, string>();

  private readonly entries = new Map<string, Reactions>();
  private readonly versions = new Map<string, number>();
  private readonly listeners = new Set<() => void>();
  private readonly waiting = new Set<string>();

  constructor(private readonly api: ReactionsApi) {}

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };

  get(momentId: string): Reactions | undefined {
    return this.entries.get(momentId);
  }

  load(momentId: string) {
    if (!this.entries.has(momentId)) this.refresh(momentId);
  }

  /** Every photo asks for itself; whatever is asked for at the same time goes out together. */
  refresh(momentId: string) {
    if (this.waiting.size === 0) setTimeout(() => void this.fetchWaiting(), 0);
    this.waiting.add(momentId);
  }

  /** The heart changes at once and goes back if the server could not be reached. */
  async toggleHeart(momentId: string) {
    const before = this.entries.get(momentId);
    const on = !before?.hearted;
    const saving = this.change(momentId, () => this.api.setHeart(momentId, on));
    if (before) this.put(momentId, { ...before, hearted: on });
    try {
      await saving;
    } catch (err) {
      const now = this.entries.get(momentId);
      if (before && now) this.put(momentId, { ...now, hearted: before.hearted });
      throw err;
    }
  }

  addComment(momentId: string, body: string) {
    return this.change(momentId, () => this.api.addComment(momentId, body));
  }

  deleteComment(momentId: string, commentId: string) {
    return this.change(momentId, () => this.api.deleteComment(commentId));
  }

  private async change(momentId: string, send: () => Promise<Reactions>) {
    const version = this.nextVersion(momentId);
    const answer = await send();
    if (this.versions.get(momentId) === version) {
      this.put(momentId, answer);
    } else {
      // Something else changed meanwhile, and either answer may be the older one.
      this.refresh(momentId);
    }
  }

  private async fetchWaiting() {
    const ids = [...this.waiting];
    this.waiting.clear();
    const requests: Promise<void>[] = [];
    for (let i = 0; i < ids.length; i += MOMENTS_PER_REQUEST) {
      requests.push(this.fetch(ids.slice(i, i + MOMENTS_PER_REQUEST)));
    }
    await Promise.all(requests);
  }

  private async fetch(ids: string[]) {
    const versions = ids.map((id) => this.versions.get(id));
    try {
      const loaded = await this.api.getReactions(ids);
      ids.forEach((id, i) => {
        // An answer from before the person's own change would undo it on screen.
        if (loaded[id] && this.versions.get(id) === versions[i]) this.entries.set(id, loaded[id]);
      });
      this.notify();
    } catch {
      // The photos stay usable without their counts; opening one asks again.
    }
  }

  private nextVersion(momentId: string): number {
    const next = (this.versions.get(momentId) ?? 0) + 1;
    this.versions.set(momentId, next);
    return next;
  }

  private put(momentId: string, reactions: Reactions) {
    this.entries.set(momentId, reactions);
    this.notify();
  }

  private notify() {
    for (const listener of this.listeners) listener();
  }
}
