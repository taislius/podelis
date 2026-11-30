#!/bin/sh
# Two ProxySQLs in front of a MySQL test server, behind one address (an
# HAProxy handing out connections in turn), as a load balancer would put
# them; and one of them on its own. For the live ProxySQL tests
# (`cargo test behind_proxysql`): writers' hostgroup 2000, readers' 2300
# (^SELECT goes there), user app / apppw.
#
#   scripts/proxysql-test-servers.sh [host:port] [root password]
#       MySQL as the containers reach it; default
#       host.docker.internal:53384, root (the local test server)
#
# Then, as it prints (16033: the two; 16034: one):
#   PODELIS_TEST_PROXYSQL_PORT=16033 PODELIS_TEST_PROXYSQL_PASSWORD=apppw \
#   PODELIS_TEST_MYSQL_PORT=… PODELIS_TEST_MYSQL_PASSWORD=… cargo test behind_proxysql
#
# `scripts/proxysql-test-servers.sh stop` removes the containers.
set -eu

net=podelis-proxysql-net
names="podelis-proxysql-1 podelis-proxysql-2 podelis-proxysql-lb podelis-proxysql-one"
if [ "${1:-}" = stop ]; then
    # shellcheck disable=SC2086 # the names, one word each
    docker rm -f $names >/dev/null 2>&1 || true
    docker network rm "$net" >/dev/null 2>&1 || true
    exit 0
fi
target=${1:-host.docker.internal:53384}
root=${2:-root}
host=${target%:*}
port=${target##*:}
proxysql=proxysql/proxysql:2.7.1
haproxy=haproxy:2.9

root_dir=$(cd "$(dirname "$0")/.." && pwd)
dir="$root_dir/target/proxysql-test"
mkdir -p "$dir"

# The address Docker gives the name, if it's one it writes (IPv4, which
# the containers reach).
gateway=--add-host=host.docker.internal:host-gateway
written=$(docker run --rm "$gateway" --entrypoint cat "$haproxy" /etc/hosts \
    | awk -v h="$host" '$2 == h { print $1; exit }')
host=${written:-$host}

# ProxySQL's users on the server: the app's, and its monitor's.
docker run --rm "$gateway" mysql:8.4 mysql -h "$host" -P "$port" -uroot -p"$root" -e "
    CREATE USER IF NOT EXISTS 'app'@'%' IDENTIFIED BY 'apppw'; GRANT ALL ON *.* TO 'app'@'%';
    CREATE USER IF NOT EXISTS 'monitor'@'%' IDENTIFIED BY 'monitor';
    GRANT USAGE, REPLICATION CLIENT ON *.* TO 'monitor'@'%';" 2>/dev/null

cat > "$dir/proxysql.cnf" <<EOF
datadir="/var/lib/proxysql"
admin_variables={ admin_credentials="admin:admin" mysql_ifaces="0.0.0.0:6032" }
mysql_variables={ threads=2 interfaces="0.0.0.0:6033" server_version="8.4.0" monitor_username="monitor" monitor_password="monitor" }
mysql_servers=( { address="$host", port=$port, hostgroup=2000 }, { address="$host", port=$port, hostgroup=2300 } )
mysql_users=( { username="app", password="apppw", default_hostgroup=2000 } )
mysql_query_rules=( { rule_id=1, active=1, match_digest="^SELECT", destination_hostgroup=2300, apply=1 } )
EOF
cat > "$dir/haproxy.cfg" <<'EOF'
defaults
  mode tcp
  timeout connect 5s
  timeout client 1h
  timeout server 1h
frontend two
  bind *:6033
  default_backend proxysqls
frontend one
  bind *:6034
  default_backend first
backend proxysqls
  balance roundrobin
  server p1 podelis-proxysql-1:6033
  server p2 podelis-proxysql-2:6033
backend first
  server p1 podelis-proxysql-1:6033
EOF

# shellcheck disable=SC2086 # the names, one word each
docker rm -f $names >/dev/null 2>&1 || true
docker network create "$net" >/dev/null 2>&1 || true
for n in 1 2; do
    docker run -d --name "podelis-proxysql-$n" --network "$net" "$gateway" \
        -v "$dir/proxysql.cnf:/etc/proxysql.cnf:ro" "$proxysql" >/dev/null
done
docker run -d --name podelis-proxysql-lb --network "$net" -p 127.0.0.1:16033:6033 -p 127.0.0.1:16034:6034 \
    -v "$dir/haproxy.cfg:/usr/local/etc/haproxy/haproxy.cfg:ro" "$haproxy" >/dev/null

# Ready: a login through each ProxySQL answers.
ready=no
for _ in $(seq 1 60); do
    if docker run --rm --network "$net" mysql:8.4 sh -c '
        for p in podelis-proxysql-1 podelis-proxysql-2; do
            mysql -h "$p" -P6033 -uapp -papppw -e "SELECT 1" >/dev/null 2>&1 || exit 1
        done'; then
        ready=yes
        break
    fi
    sleep 1
done
if [ "$ready" != yes ]; then
    echo "ProxySQL doesn't answer:" >&2
    docker logs --tail 20 podelis-proxysql-1 >&2
    exit 1
fi

echo "PODELIS_TEST_PROXYSQL_PORT=16033 PODELIS_TEST_PROXYSQL_USER=app PODELIS_TEST_PROXYSQL_PASSWORD=apppw"
