CREATE TABLE users (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    github_id  bigint NOT NULL UNIQUE,
    login      text NOT NULL CHECK (char_length(login) BETWEEN 1 AND 100),
    created_at timestamptz NOT NULL DEFAULT now()
);

-- Only a hash of the session key is stored, so a copy of this table opens no session.
CREATE TABLE sessions (
    key_hash   bytea PRIMARY KEY CHECK (octet_length(key_hash) = 32),
    user_id    bigint NOT NULL REFERENCES users ON DELETE CASCADE,
    expires_at timestamptz NOT NULL
);

-- A bot never changes: a new upload is a new bot with a new rating.
CREATE TABLE bots (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- NULL for the built-in bots.
    user_id    bigint REFERENCES users,
    name       text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 40),
    sha256     bytea NOT NULL CHECK (octet_length(sha256) = 32),
    size       integer NOT NULL CHECK (size > 0),
    rating     integer NOT NULL DEFAULT 1200,
    games      integer NOT NULL DEFAULT 0,
    active     boolean NOT NULL DEFAULT true,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX bots_active_name ON bots (user_id, name) NULLS NOT DISTINCT WHERE active;
CREATE INDEX bots_ladder ON bots (rating DESC, id) WHERE active;

CREATE TABLE matches (
    id            bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    first_bot     bigint NOT NULL REFERENCES bots,
    second_bot    bigint NOT NULL REFERENCES bots CHECK (second_bot <> first_bot),
    -- The bits of an unsigned 64-bit number.
    seed          bigint NOT NULL,
    -- The user who asked for the match, or NULL for a rated ladder match.
    requested_by  bigint REFERENCES users,
    status        text NOT NULL DEFAULT 'queued'
                  CHECK (status IN ('queued', 'running', 'finished', 'failed')),
    attempts      integer NOT NULL DEFAULT 0,
    -- A running match whose worker has not reported back by then is tried again.
    lease_until   timestamptz,
    created_at    timestamptz NOT NULL DEFAULT now(),
    finished_at   timestamptz,
    -- The columns below are set when the match is finished.
    outcome       smallint CHECK (outcome IN (0, 1, 2)),
    turns         integer,
    first_health  smallint,
    second_health smallint,
    first_crash   text,
    second_crash  text,
    -- Set for rated matches.
    first_change  integer,
    second_change integer,
    CHECK ((status = 'running') = (lease_until IS NOT NULL)),
    CHECK ((status = 'finished') = (outcome IS NOT NULL))
);
CREATE INDEX matches_open ON matches (id) WHERE status IN ('queued', 'running');
CREATE INDEX matches_first_bot ON matches (first_bot, id DESC);
CREATE INDEX matches_second_bot ON matches (second_bot, id DESC);
CREATE INDEX matches_requested_by ON matches (requested_by, created_at)
    WHERE requested_by IS NOT NULL;

-- Kept apart from the matches, so that lists of matches stay fast.
CREATE TABLE replays (
    match_id   bigint PRIMARY KEY REFERENCES matches ON DELETE CASCADE,
    data       bytea NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX replays_created_at ON replays (created_at);
