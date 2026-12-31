#!/usr/bin/env bash
# Real Nextcloud integration test: disposable hosted-runner only.
set -euo pipefail
[[ "${GITHUB_ACTIONS:-}" == true && "${RUNNER_OS:-}" == Linux ]] || { echo "Run only on an isolated GitHub-hosted Linux runner."; exit 2; }
export FINQA_OWNER_PW="$(openssl rand -hex 20)"
export FINQA_PARTNER_PW="$(openssl rand -hex 20)"
ADMIN_PW="$(openssl rand -hex 20)"
NAME="finanses-ci-${GITHUB_RUN_ID}-${GITHUB_RUN_ATTEMPT}"
trap 'docker rm -f "$NAME" >/dev/null 2>&1 || true' EXIT
docker run -d --rm --name "$NAME" -p 127.0.0.1:18080:80 \
  -e SQLITE_DATABASE=finance_qa -e NEXTCLOUD_ADMIN_USER=finqaadmin \
  -e NEXTCLOUD_ADMIN_PASSWORD="$ADMIN_PW" -e NEXTCLOUD_TRUSTED_DOMAINS="127.0.0.1" \
  nextcloud:32.0.15-apache >/dev/null
ready=0
for i in {1..120}; do
  if curl -fsS http://127.0.0.1:18080/status.php | python3 -c 'import json,sys; assert json.load(sys.stdin)["installed"]' 2>/dev/null; then ready=1; break; fi
  sleep 2
done
[[ "$ready" == 1 ]] || { echo 'Disposable Nextcloud did not start'; exit 1; }
docker exec -u www-data -e OC_PASS="$FINQA_OWNER_PW" "$NAME" php occ user:add --password-from-env finqaowner
docker exec -u www-data -e OC_PASS="$FINQA_PARTNER_PW" "$NAME" php occ user:add --password-from-env finqapartner
for name in Finanses-shared Finanses-plan Finanses-private; do
  curl -fsS -X MKCOL -u "finqaowner:$FINQA_OWNER_PW" "http://127.0.0.1:18080/remote.php/dav/files/finqaowner/$name" >/dev/null
done
for spec in 'Finanses-shared:15' 'Finanses-plan:1'; do
  dir="${spec%:*}"; perms="${spec#*:}"
  curl -fsS -u "finqaowner:$FINQA_OWNER_PW" -H 'OCS-APIRequest: true' \
    --data-urlencode "path=/$dir" --data-urlencode "shareType=0" \
    --data-urlencode 'shareWith=finqapartner' --data-urlencode "permissions=$perms" \
    'http://127.0.0.1:18080/ocs/v2.php/apps/files_sharing/api/v1/shares?format=json' |
    python3 -c 'import sys,json; response=json.load(sys.stdin)["ocs"]["meta"]; assert int(response["statuscode"]) in (100,200), response["statuscode"]'
done
cargo test --locked --manifest-path src-tauri/Cargo.toml sync::tests::real_nextcloud_disposable -- --ignored --nocapture --test-threads=1
