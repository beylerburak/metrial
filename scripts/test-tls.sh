#!/usr/bin/env bash
# Isolated HTTP-01 integration test; no shared database, compose or panel service.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d /tmp/mt-tls-XXXXXX)
cleanup() {
  result=$?
  if [ "$result" -ne 0 ]; then docker logs mt-tls-pebble 2>&1 | tail -40; docker logs mt-tls-dns 2>&1 | tail -10; fi
  docker rm -f mt-tls-nginx mt-tls-pebble mt-tls-dns >/dev/null 2>&1 || true
  docker network rm mt-tls-net >/dev/null 2>&1 || true
  rm -rf "$work"
}
# Refuse to delete containers belonging to another active test run.
for name in mt-tls-nginx mt-tls-pebble mt-tls-dns; do
  if docker inspect "$name" >/dev/null 2>&1; then echo "Container $name already exists" >&2; exit 1; fi
done
trap cleanup EXIT
chmod 755 "$work"
mkdir -p "$work"/{sites,www,logs,tls/challenges}
printf 'TLS engine OK\n' > "$work/www/index.html"
cat > "$work/sites/site.conf" <<'CONF'
server {
    listen 80;
    server_name tls.test www.tls.test;
    location ^~ /.well-known/acme-challenge/ {
        alias /work/tls/challenges/;
        default_type text/plain;
    }
    location / { root /work/www; }
}
CONF
cat > "$work/pebble.json" <<'JSON'
{"pebble":{"listenAddress":"0.0.0.0:14000","managementListenAddress":"0.0.0.0:15000","certificate":"test/certs/localhost/cert.pem","privateKey":"test/certs/localhost/key.pem","httpPort":80,"tlsPort":443,"ocspResponderURL":"","externalAccountBindingRequired":false}}
JSON
docker network create mt-tls-net >/dev/null
docker run -d --name mt-tls-nginx --network mt-tls-net -p 127.0.0.1::443 -p 127.0.0.1::80 -v "$work:/work" -v "$work/sites:/etc/nginx/conf.d" nginx:1.29-alpine >/dev/null
docker run -d --name mt-tls-dns --network mt-tls-net -p 127.0.0.1::8055 ghcr.io/letsencrypt/pebble-challtestsrv:latest >/dev/null
dns_ip=$(docker inspect -f '{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}' mt-tls-dns)
nginx_ip=$(docker inspect -f '{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}' mt-tls-nginx)
dns_port=$(docker port mt-tls-dns 8055/tcp | cut -d: -f2)
curl --retry 10 --retry-connrefused --retry-all-errors --retry-delay 1 -fsS -X POST -d "{\"ip\":\"$nginx_ip\"}" "http://127.0.0.1:$dns_port/set-default-ipv4"
curl -fsS -X POST -d '{"ip":""}' "http://127.0.0.1:$dns_port/set-default-ipv6"
docker run -d --name mt-tls-pebble --network mt-tls-net -p 127.0.0.1::14000 -p 127.0.0.1::15000 -e PEBBLE_VA_NOSLEEP=1 -e PEBBLE_VA_ALWAYS_VALID=0 -v "$work/pebble.json:/test/custom.json:ro" ghcr.io/letsencrypt/pebble:latest -config /test/custom.json -dnsserver "$dns_ip:8053" >/dev/null
docker cp mt-tls-pebble:/test/certs/pebble.minica.pem "$work/pebble.minica.pem" >/dev/null
acme_port=$(docker port mt-tls-pebble 14000/tcp | cut -d: -f2)
export TLS_E2E_ROOT="$work" TLS_E2E_DIRECTORY="https://localhost:$acme_port/dir"
curl --retry 10 --retry-connrefused --retry-all-errors --retry-delay 1 --cacert "$work/pebble.minica.pem" -fsS "$TLS_E2E_DIRECTORY" >/dev/null
cargo test hosting::tls::tests::pebble_nginx_e2e -- --ignored --nocapture
https_port=$(docker port mt-tls-nginx 443/tcp | cut -d: -f2)
http_port=$(docker port mt-tls-nginx 80/tcp | cut -d: -f2)
# Obtain the private test CA trust anchor through Pebble's internal management API.
management_port=$(docker port mt-tls-pebble 15000/tcp | cut -d: -f2)
curl --cacert "$work/pebble.minica.pem" -fsS "https://localhost:$management_port/roots/0" > "$work/root.pem"
for i in {1..10}; do
  if curl --noproxy '*' --cacert "$work/root.pem" --resolve "tls.test:$https_port:127.0.0.1" -fsS "https://tls.test:$https_port/" > "$work/response"; then break; fi
  sleep 1
done
rg -q 'TLS engine OK' "$work/response"
curl --noproxy '*' --cacert "$work/root.pem" --resolve "www.tls.test:$https_port:127.0.0.1" -fsS "https://www.tls.test:$https_port/" | rg -q 'TLS engine OK'
curl --noproxy '*' -sSI -H 'Host: tls.test' "http://127.0.0.1:$http_port/" | rg -q '308'
curl --noproxy '*' --cacert "$work/root.pem" --resolve "tls.test:$https_port:127.0.0.1" -sSI "https://tls.test:$https_port/" | rg -qi 'strict-transport-security'
# Self-signed identity mismatch on this deliberately synthetic second vhost is
# irrelevant to its suspension check; the real issued vhost above verifies trust.
code=$(curl --noproxy '*' -ksS -o /dev/null -w '%{http_code}' --resolve "second.test:$https_port:127.0.0.1" "https://second.test:$https_port/")
test "$code" = 503
echo 'Pebble HTTP-01, restored account, trusted HTTPS + www, redirect, HSTS, suspension and multi-vhost QUIC nginx -t passed.'
