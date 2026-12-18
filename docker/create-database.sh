#!/bin/sh
# Runs once, when the database is created. The server and the worker use a role that owns
# only their own database and is not a superuser.
set -eu
psql --set ON_ERROR_STOP=1 --set password="$ARENA_DB_PASSWORD" --username postgres <<'SQL'
CREATE ROLE arena LOGIN PASSWORD :'password';
CREATE DATABASE arena OWNER arena;
REVOKE CONNECT ON DATABASE postgres FROM PUBLIC;
SQL
