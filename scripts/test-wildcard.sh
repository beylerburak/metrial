#!/usr/bin/env bash
# Isolated DNS-01 (wildcard) integration test: Pebble + pebble-challtestsrv in `mt-wild-*`
# containers. No shared database, compose or panel service.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d /tmp/mt-wild-XXXXXX)
cleanup() {
  result=$?
  if [ "$result" -ne 0 ]; then docker logs mt-wild-pebble 2>&1 | tail -40; docker logs mt-wild-dns 2>&1 | tail -10; fi
  docker rm -f mt-wild-pebble mt-wild-dns >/dev/null 2>&1 || true
  docker network rm mt-wild-net >/dev/null 2>&1 || true
  rm -rf "$work"
}
for name in mt-wild-pebble mt-wild-dns; do
  if docker inspect "$name" >/dev/null 2>&1; then echo "Container $name already exists" >&2; exit 1; fi
done
trap cleanup EXIT
chmod 755 "$work"
cat > "$work/pebble.json" <<'JSON'
{"pebble":{"listenAddress":"0.0.0.0:14000","managementListenAddress":"0.0.0.0:15000","certificate":"test/certs/localhost/cert.pem","privateKey":"test/certs/localhost/key.pem","httpPort":80,"tlsPort":443,"ocspResponderURL":"","externalAccountBindingRequired":false}}
JSON
docker network create mt-wild-net >/dev/null
docker run -d --name mt-wild-dns --network mt-wild-net -p 127.0.0.1::8055 -p 127.0.0.1::8053/udp ghcr.io/letsencrypt/pebble-challtestsrv:latest >/dev/null
dns_ip=$(docker inspect -f '{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}' mt-wild-dns)
mgmt_port=$(docker port mt-wild-dns 8055/tcp | head -1 | cut -d: -f2)
dns_port=$(docker port mt-wild-dns 8053/udp | head -1 | cut -d: -f2)
curl --retry 10 --retry-connrefused --retry-all-errors --retry-delay 1 -fsS -X POST -d '{"ip":"127.0.0.1"}' "http://127.0.0.1:$mgmt_port/set-default-ipv4" >/dev/null
docker run -d --name mt-wild-pebble --network mt-wild-net -p 127.0.0.1::14000 -e PEBBLE_VA_NOSLEEP=1 -e PEBBLE_VA_ALWAYS_VALID=0 -v "$work/pebble.json:/test/custom.json:ro" ghcr.io/letsencrypt/pebble:latest -config /test/custom.json -dnsserver "$dns_ip:8053" >/dev/null
docker cp mt-wild-pebble:/test/certs/pebble.minica.pem "$work/pebble.minica.pem" >/dev/null
acme_port=$(docker port mt-wild-pebble 14000/tcp | head -1 | cut -d: -f2)
export TLS_E2E_ROOT="$work" TLS_E2E_DIRECTORY="https://localhost:$acme_port/dir"
export TLS_E2E_CHALLTEST="http://127.0.0.1:$mgmt_port" METRIAL_ACME_DNS_SERVERS="127.0.0.1:$dns_port"
curl --retry 10 --retry-connrefused --retry-all-errors --retry-delay 1 --cacert "$work/pebble.minica.pem" -fsS "$TLS_E2E_DIRECTORY" >/dev/null
cargo test hosting::tls::tests::pebble_wildcard_dns01_e2e -- --ignored --nocapture
echo 'Pebble DNS-01: wildcard issue with provider, cleanup, timeout error and manual begin/complete passed.'
