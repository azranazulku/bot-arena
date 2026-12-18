// End-to-end tests of the full version in its real containers: `node tests/e2e/run.mjs`.
//
// Uses its own Compose project, port and volumes, and removes them at the end, so a running
// Bot Arena and its data are not affected. Needs Docker, Node.js and `make -C bots`.

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash, randomBytes } from "node:crypto";
import { readFileSync } from "node:fs";
import { setTimeout as sleep } from "node:timers/promises";

const ROOT = new URL("../..", import.meta.url).pathname;
const PROJECT = "bot-arena-e2e";
const PORT = "18080";
const ORIGIN = `http://localhost:${PORT}`;
const secret = () => randomBytes(32).toString("hex");
const env = {
  ...process.env,
  PORT,
  POSTGRES_PASSWORD: secret(),
  ARENA_DB_PASSWORD: secret(),
  GITHUB_CLIENT_ID: "e2e-id",
  GITHUB_CLIENT_SECRET: secret(),
};

function run(program, args, options = {}) {
  return execFileSync(program, args, {
    cwd: ROOT,
    env,
    encoding: "utf8",
    ...options,
  });
}
const compose = (...args) =>
  run("docker", [
    "compose",
    "--progress",
    "quiet",
    "--env-file",
    "/dev/null",
    "-p",
    PROJECT,
    ...args,
  ]);
const sql = (query) =>
  compose(
    "exec",
    "-T",
    "postgres",
    "psql",
    "-U",
    "postgres",
    "-d",
    "arena",
    "-Atc",
    query,
  ).trim();

/** Runs a command that must fail, and returns what it printed. */
function failure(action) {
  try {
    action();
  } catch (error) {
    return `${error.stdout}${error.stderr}`;
  }
  assert.fail("the command should have failed");
}

async function until(what, seconds, check) {
  const end = Date.now() + seconds * 1000;
  for (;;) {
    const result = await check();
    if (result) return result;
    assert.ok(Date.now() < end, `${what} did not happen within ${seconds} s`);
    await sleep(500);
  }
}

async function api(path, options) {
  const response = await fetch(ORIGIN + path, options);
  assert.ok(
    response.ok,
    `${path}: ${response.status} ${await response.clone().text()}`,
  );
  return response.status === 204 ? null : response.json();
}

/**
 * Logs a new user in by writing a session to the database. The server has no way around
 * GitHub; whoever can do this controls the database anyway.
 */
async function login(id) {
  const key = secret();
  const hash = createHash("sha256").update(key).digest("hex");
  sql(`WITH u AS (INSERT INTO users (github_id, login) VALUES (${id}, 'user${id}') RETURNING id)
       INSERT INTO sessions SELECT '\\x${hash}', id, now() + interval '1 hour' FROM u`);
  const cookie = `__Host-session=${key}`;
  const { csrfToken } = await api("/api/me", { headers: { cookie } });
  const headers = { cookie, origin: ORIGIN, "x-csrf-token": csrfToken };
  return {
    upload: (name, program) =>
      api(`/api/bots?name=${name}`, { method: "POST", headers, body: program }),
    challenge: (bot, opponent) =>
      api("/api/matches", {
        method: "POST",
        headers: { ...headers, "content-type": "application/json" },
        body: JSON.stringify({ bot, opponent }),
      }),
  };
}

const finished = (id) =>
  until(`the end of match ${id}`, 60, async () => {
    const match = await api(`/api/matches/${id}`);
    assert.notEqual(match.status, "failed");
    return match.status === "finished" && match;
  });

const containers = () =>
  JSON.parse(
    run("docker", ["inspect", ...compose("ps", "-q").trim().split("\n")]),
  );
const service = (container) =>
  container.Config.Labels["com.docker.compose.service"];

const tests = {
  "every container is locked down"() {
    const all = Object.fromEntries(containers().map((c) => [service(c), c]));
    assert.deepEqual(Object.keys(all).sort(), [
      "postgres",
      "runner",
      "server",
      "worker",
    ]);
    for (const [name, { Config, HostConfig }] of Object.entries(all)) {
      assert.ok(
        !["", "0", "root"].includes(Config.User.split(":")[0]),
        `${name} runs as root`,
      );
      assert.ok(HostConfig.ReadonlyRootfs, name);
      assert.deepEqual(HostConfig.CapDrop, ["ALL"], name);
      assert.ok(!HostConfig.CapAdd?.length && !HostConfig.Privileged, name);
      assert.deepEqual(
        HostConfig.SecurityOpt,
        ["no-new-privileges:true"],
        name,
      );
      assert.ok(
        HostConfig.Memory > 0 &&
          HostConfig.NanoCpus > 0 &&
          HostConfig.PidsLimit > 0,
      );
      const published = Object.values(HostConfig.PortBindings ?? {}).flat();
      const expected =
        name === "server" ? [{ HostIp: "127.0.0.1", HostPort: PORT }] : [];
      assert.deepEqual(published, expected, name);
    }
    assert.equal(all.runner.HostConfig.NetworkMode, "none");
    assert.deepEqual(
      all.runner.Mounts.map((mount) => mount.Destination),
      ["/run/arena"],
    );
    for (const name of ["runner", "worker"]) {
      const text = JSON.stringify(all[name].Config);
      assert.ok(
        !text.includes(env.GITHUB_CLIENT_SECRET) &&
          !text.includes(env.POSTGRES_PASSWORD),
      );
    }
    assert.ok(
      !JSON.stringify(all.runner.Config).includes(env.ARENA_DB_PASSWORD),
    );
  },

  "the runner reaches nothing"() {
    const addresses = containers().flatMap((c) =>
      Object.values(c.NetworkSettings.Networks)
        .filter((network) => network.IPAddress)
        .flatMap(({ IPAddress, Gateway }) => [
          `${IPAddress}:5432`,
          `${IPAddress}:8080`,
          ...(Gateway ? [`${Gateway}:${PORT}`] : []),
        ]),
    );
    assert.ok(addresses.length >= 6);
    addresses.push(
      "postgres:5432",
      "server:8080",
      "1.1.1.1:443",
      "169.254.169.254:80",
    );
    const probe = ["/arena-runner", "check-isolation", ...addresses];
    assert.equal(compose("exec", "-T", "runner", ...probe), "isolated\n");
  },

  "the probe notices missing isolation"() {
    const probe = (...options) =>
      failure(() =>
        run(
          "docker",
          [
            "run",
            "--rm",
            ...options,
            "bot-arena-runner",
            "check-isolation",
            "postgres:5432",
            "1.1.1.1:443",
          ],
          { stdio: "pipe" },
        ),
      );
    // In the worker's network only the database can be reached, not the internet.
    const worker = probe("--network", `${PROJECT}_database`);
    assert.match(worker, /can connect to postgres:5432/);
    assert.doesNotMatch(worker, /1\.1\.1\.1/);
    assert.match(worker, /has the network interface "eth0"/);
    assert.match(worker, /can gain privileges/);
    assert.match(probe("--user", "0"), /runs as root/);
  },

  "the server and the worker are not superusers of the database"() {
    assert.equal(
      sql(
        "SELECT rolsuper OR rolcreatedb OR rolcreaterole FROM pg_roles WHERE rolname = 'arena'",
      ),
      "f",
    );
    assert.equal(
      sql(
        "SELECT DISTINCT usename FROM pg_stat_activity WHERE client_addr IS NOT NULL",
      ),
      "arena",
    );
  },

  async "the web app and login work"() {
    const page = await fetch(`${ORIGIN}/`);
    assert.match(await page.text(), /<app-root>/);
    assert.match(
      page.headers.get("content-security-policy"),
      /^default-src 'none'/,
    );
    const response = await fetch(`${ORIGIN}/api/auth/login`, {
      redirect: "manual",
    });
    const target = new URL(response.headers.get("location"));
    assert.equal(target.origin, "https://github.com");
    assert.equal(
      target.searchParams.get("redirect_uri"),
      `${ORIGIN}/api/auth/callback`,
    );
  },

  async "malicious bots lose and disturb nothing"() {
    const build = `${ROOT}/bots/build`;
    const hunter = (await api("/api/ladder")).find(
      (bot) => bot.name === "hunter",
    );
    const before = containers().map((c) => [
      service(c),
      c.Id,
      c.State.StartedAt,
    ]);
    const names = [
      "bad_pointer",
      "infinite_loop",
      "linux_socket",
      "panic",
      "unknown_call",
      "wild_write",
    ];
    const users = [await login(1), await login(2)];
    const matches = [];
    const bots = [];
    for (const [index, name] of names.entries()) {
      const user = users[index % 2];
      const bot = await user.upload(
        name,
        readFileSync(`${build}/malicious/${name}.elf`),
      );
      bots.push(bot.id);
      matches.push([name, (await user.challenge(bot.id, hunter.id)).id]);
    }
    // They also play each other.
    matches.push([
      "bad_pointer",
      (await users[0].challenge(bots[0], bots[1])).id,
    ]);
    const reasons = {};
    for (const [name, id] of matches.slice(0, names.length)) {
      const match = await finished(id);
      assert.equal(match.outcome, 2, `${name} did not lose`);
      reasons[name] = match.sides[0].crash;
      const replay = await fetch(`${ORIGIN}/api/matches/${id}/replay`);
      assert.ok(replay.ok && (await replay.arrayBuffer()).byteLength > 100);
    }
    await finished(matches.at(-1)[1]);
    console.log("  ", reasons);
    for (const name of names) {
      // An endless loop is not an error: the bot just never does anything.
      assert.equal(reasons[name] === null, name === "infinite_loop", name);
    }
    assert.equal(reasons.linux_socket, reasons.unknown_call);

    // Nothing was restarted, and no process is left over.
    const after = containers();
    assert.deepEqual(
      after.map((c) => [service(c), c.Id, c.State.StartedAt]),
      before,
    );
    assert.ok(after.every((c) => c.RestartCount === 0 && !c.State.OOMKilled));
    compose("pause", "worker");
    try {
      const runner = after.find((c) => service(c) === "runner").Id;
      await until("the end of all match processes", 30, () => {
        const processes = run("docker", ["top", runner]);
        return !/arena-runner match/.test(processes);
      });
    } finally {
      compose("unpause", "worker");
    }
  },

  async "the ladder fills itself and survives a restart of the runner"() {
    compose("restart", "runner");
    const count = () =>
      Number(
        sql(
          "SELECT count(*) FROM matches WHERE requested_by IS NULL AND status = 'finished'",
        ),
      );
    const before = count();
    await until("new ladder matches", 60, () => count() > before + 3);
    assert.equal(
      sql("SELECT count(*) FROM matches WHERE status = 'failed'"),
      "0",
    );
    const ratings = sql("SELECT sum(rating) - 1200 * count(*) FROM bots");
    assert.equal(ratings, "0", "one bot's gain must be the other's loss");
  },
};

const down = () => compose("down", "--volumes", "--timeout", "2");
let failed = 0;
try {
  compose("up", "--detach", "--wait", ...process.argv.slice(2));
  for (const [name, test] of Object.entries(tests)) {
    try {
      await test();
      console.log(`ok   ${name}`);
    } catch (error) {
      failed++;
      console.log(`FAIL ${name}\n${error.stack}`);
    }
  }
} finally {
  if (failed) console.log(compose("logs", "--no-color", "--tail", "50"));
  down();
}
console.log(failed ? `${failed} tests failed` : "all tests passed");
process.exitCode = failed ? 1 : 0;
