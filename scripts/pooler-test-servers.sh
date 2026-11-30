#!/bin/sh
# PgBouncer in front of a PostgreSQL test server, for the live pooler test
# (`cargo test live_pgbouncer`): a database pooled by transaction
# (`podelis_tx`) and one by session (`podelis_session`), on port 56432.
# Round robin, so a pool with two server sessions hands each transaction
# another: what Podėlis must notice and refuse at connect.
#
#   scripts/pooler-test-servers.sh [host:port] [password]
#       PostgreSQL as the container reaches it; default
#       host.docker.internal:55432, postgres (the local test server)
#
# Then, as it prints:
#   PODELIS_TEST_PGBOUNCER_PORT=56432 PODELIS_TEST_PGBOUNCER_PASSWORD=… cargo test live_pgbouncer
#
# `scripts/pooler-test-servers.sh stop` removes the container.
set -eu

name=podelis-pgbouncer
if [ "${1:-}" = stop ]; then
    docker rm -f "$name" >/dev/null 2>&1 || true
    exit 0
fi
target=${1:-host.docker.internal:55432}
password=${2:-postgres}
host=${target%:*}
port=${target##*:}
image=edoburu/pgbouncer:v1.25.2-p0
gateway=--add-host=host.docker.internal:host-gateway
# The address Docker gives the name, if it's one it writes (IPv4): PgBouncer
# would take every address the name has, an IPv6 one it can't reach
# among them, and its pool could keep one server session, not two.
written=$(docker run --rm "$gateway" --entrypoint cat "$image" /etc/hosts \
    | awk -v h="$host" '$2 == h { print $1; exit }')
host=${written:-$host}

root=$(cd "$(dirname "$0")/.." && pwd)
dir="$root/target/pooler-test"
mkdir -p "$dir"
cat > "$dir/pgbouncer.ini" <<EOF
[databases]
podelis_tx = host=$host port=$port dbname=postgres pool_mode=transaction
podelis_session = host=$host port=$port dbname=postgres pool_mode=session

[pgbouncer]
listen_addr = 0.0.0.0
listen_port = 6432
auth_type = plain
auth_file = /etc/pgbouncer/userlist.txt
server_round_robin = 1
default_pool_size = 4
ignore_startup_parameters = extra_float_digits,options
EOF
# A quote in it doubled, as PgBouncer's file has it.
printf '"postgres" "%s"\n' "$(printf '%s' "$password" | sed 's/"/""/g')" > "$dir/userlist.txt"

docker rm -f "$name" >/dev/null 2>&1 || true
docker run -d --name "$name" -p 127.0.0.1:56432:6432 "$gateway" -v "$dir:/etc/pgbouncer" "$image" >/dev/null

# Ready: PgBouncer itself says it listens, its config read (Docker's
# port answers before it does), and it's still running.
ready=no
for _ in $(seq 1 30); do
    if [ "$(docker inspect -f '{{.State.Running}}' "$name" 2>/dev/null)" != true ]; then
        break
    fi
    if docker logs "$name" 2>&1 | grep -q 'listening on 0.0.0.0:6432'; then
        ready=yes
        break
    fi
    sleep 1
done
if [ "$ready" != yes ]; then
    echo "PgBouncer isn't listening:" >&2
    docker logs --tail 20 "$name" >&2
    exit 1
fi

echo "PODELIS_TEST_PGBOUNCER_PORT=56432 PODELIS_TEST_PGBOUNCER_PASSWORD=$password"
