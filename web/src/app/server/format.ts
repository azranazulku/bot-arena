import { MatchInfo } from './api';

/** Says in a few words how a match went. Contains a bot's name: show it as plain text. */
export function describeResult(match: MatchInfo): string {
  switch (match.status) {
    case 'queued':
      return 'Waiting';
    case 'running':
      return 'Being played';
    case 'failed':
      return 'Could not be played';
    case 'finished':
      return match.outcome ? `${match.sides[match.outcome - 1].name} wins` : 'Draw';
  }
}

const TIME = new Intl.DateTimeFormat('en', { dateStyle: 'medium', timeStyle: 'short' });

/** Formats seconds since 1970 in the user's time zone. */
export function formatTime(seconds: number): string {
  return TIME.format(seconds * 1000);
}
