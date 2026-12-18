import { Injectable, signal } from '@angular/core';

// What the server sends. Names of bots and users come from users: only ever show them as
// plain text.

export interface User {
  readonly login: string;
  readonly csrfToken: string;
}

export interface LadderBot {
  readonly id: number;
  readonly name: string;
  /** The owner's name on GitHub, or null for a built-in bot. */
  readonly owner: string | null;
  readonly rating: number;
  readonly games: number;
  readonly active: boolean;
}

export interface Side {
  readonly bot: number;
  readonly name: string;
  readonly owner: string | null;
  readonly ratingChange: number | null;
}

export interface MatchInfo {
  readonly id: number;
  /** A 64-bit number, which JavaScript's numbers cannot hold. */
  readonly seed: string;
  readonly status: 'queued' | 'running' | 'finished' | 'failed';
  readonly rated: boolean;
  /** Seconds since 1970. */
  readonly createdAt: number;
  readonly outcome: 0 | 1 | 2 | null;
  readonly turns: number | null;
  readonly hasReplay: boolean;
  readonly sides: readonly [Side, Side];
}

/** Talks to the server that delivered this page. Errors have a message for the user. */
@Injectable({ providedIn: 'root' })
export class Api {
  private readonly _user = signal<User | null | undefined>(undefined);
  /** Null if nobody is logged in, undefined until that is known. */
  readonly user = this._user.asReadonly();

  constructor() {
    void this.loadUser();
  }

  private async loadUser(): Promise<void> {
    try {
      this._user.set(await this.json<User>('me'));
    } catch {
      this._user.set(null);
    }
  }

  ladder(): Promise<LadderBot[]> {
    return this.json('ladder');
  }

  myBots(): Promise<LadderBot[]> {
    return this.json('bots');
  }

  matches(bot: number | null, before: number | null): Promise<MatchInfo[]> {
    const query = new URLSearchParams();
    if (bot !== null) query.set('bot', `${bot}`);
    if (before !== null) query.set('before', `${before}`);
    return this.json(`matches?${query}`);
  }

  match(id: number): Promise<MatchInfo> {
    return this.json(`matches/${id}`);
  }

  async replay(id: number): Promise<Uint8Array<ArrayBuffer>> {
    const response = await this.request(`matches/${id}/replay`);
    return new Uint8Array(await response.arrayBuffer());
  }

  async upload(name: string, program: Uint8Array<ArrayBuffer>): Promise<void> {
    await this.change('POST', `bots?${new URLSearchParams({ name })}`, {
      body: new Blob([program]),
    });
  }

  async retire(bot: number): Promise<void> {
    await this.change('DELETE', `bots/${bot}`);
  }

  /** Asks for a match and returns its number. */
  async challenge(bot: number, opponent: number): Promise<number> {
    const response = await this.change('POST', 'matches', {
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ bot, opponent }),
    });
    return (await response.json()).id;
  }

  async logOut(): Promise<void> {
    await this.change('POST', 'auth/logout');
    this._user.set(null);
  }

  /** Sends a request that changes something. It needs the token of the session. */
  private change(method: string, path: string, options: RequestInit = {}): Promise<Response> {
    const token = this._user()?.csrfToken ?? '';
    const headers = { ...options.headers, 'X-CSRF-Token': token };
    return this.request(path, { ...options, method, headers });
  }

  private async json<T>(path: string): Promise<T> {
    return (await this.request(path)).json();
  }

  private async request(path: string, options?: RequestInit): Promise<Response> {
    let response: Response;
    try {
      response = await fetch(`/api/${path}`, options);
    } catch {
      throw new Error('the server cannot be reached');
    }
    if (response.ok) return response;
    if (response.status === 401) this._user.set(null);
    const body = await response.json().catch(() => null);
    throw new Error(body?.error ?? `the server answered with the error ${response.status}`);
  }
}

export function messageOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
