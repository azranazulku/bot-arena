import { parsePage } from './page';

describe('parsePage', () => {
  it('reads every kind of address', () => {
    expect(parsePage('#/ladder')).toEqual({ kind: 'ladder' });
    expect(parsePage('#/bots')).toEqual({ kind: 'bots' });
    expect(parsePage('#/matches')).toEqual({ kind: 'matches', bot: null });
    expect(parsePage('#/bots/7/matches')).toEqual({ kind: 'matches', bot: 7 });
    expect(parsePage('#/matches/12')).toEqual({ kind: 'match', id: 12 });
  });

  it('shows the playground for anything else', () => {
    for (const hash of ['', '#/', '#/matches/x', '#/matches/1/../../x', '#/bots/-1/matches']) {
      expect(parsePage(hash)).toEqual({ kind: 'playground' });
    }
  });
});
