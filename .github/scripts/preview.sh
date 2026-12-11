#!/usr/bin/env bash
# Deploys or removes one PR's preview. Run by .github/workflows/preview.yml:
#
#   preview.sh deploy    build must exist at target/lambda/portfolio/bootstrap.zip
#   preview.sh cleanup
#
# Each PR gets a Neon branch, a `pr-<n>` alias of the `portfolio-preview` function with a
# public function URL, and the `pr-<n>` key prefix in the preview Redis database.
#
# Needs: PR_NUMBER, AWS credentials for the preview role, NEON_API_KEY, NEON_PROJECT_ID,
# NEON_DATABASE, NEON_ROLE, PREVIEW_REDIS_URL, and the app's settings as APP_<NAME>
# variables (APP_DB_SCHEMA, APP_RESEND_API_KEY, ...). Empty APP_ values are left unset.
set -euo pipefail

: "${PR_NUMBER:?}" "${NEON_API_KEY:?}" "${NEON_PROJECT_ID:?}"

FUNCTION=portfolio-preview
ALIAS="pr-${PR_NUMBER}"
ZIP=target/lambda/portfolio/bootstrap.zip
NEON_API="https://console.neon.tech/api/v2/projects/${NEON_PROJECT_ID}"
export AWS_REGION=ap-southeast-1

# Settings a preview must never get: they would purge production's Cloudflare cache, open
# production's chat relay, or demand the header only Cloudflare adds.
FORBIDDEN=(CLOUDFLARE_API_TOKEN CLOUDFLARE_ZONE_ID ORIGIN_SECRET CHAT_TICKET_KEY)

neon() {
  curl -fsS -H "Authorization: Bearer ${NEON_API_KEY}" -H "Accept: application/json" "$@"
}

# The id of this PR's Neon branch, or nothing.
branch_id() {
  neon "${NEON_API}/branches" | jq -r --arg n "$ALIAS" '.branches[] | select(.name == $n) | .id' | head -n1
}

# Direct, like production: the app sets `search_path` as a startup option, which Neon's
# pooler rejects. The API returns a pooled URI unless asked not to.
connection_uri() { # branch id
  neon -G "${NEON_API}/connection_uri" \
    --data-urlencode "branch_id=$1" \
    --data-urlencode "database_name=${NEON_DATABASE:?}" \
    --data-urlencode "role_name=${NEON_ROLE:?}" \
    --data-urlencode "pooled=false" | jq -r '.uri'
}

# The Lambda environment, as `update-function-configuration --environment` JSON.
lambda_env() { # db url, domain
  local name
  for name in "${FORBIDDEN[@]}"; do
    if [ -n "$(printenv "APP_${name}" || true)" ]; then
      echo "APP_${name} must not be set for previews" >&2
      return 1
    fi
  done
  jq -n --arg db "$1" --arg domain "$2" --arg schema "$ALIAS" '
    env
    | with_entries(select((.key | startswith("APP_")) and .value != ""))
    | with_entries(.key |= ltrimstr("APP_"))
    + { ENVIRONMENT: "stg", DB_URL: $db, DOMAIN: $domain, REDIS_SCHEMA: $schema,
        REDIS_URL: env.PREVIEW_REDIS_URL, SERVE_STATIC: "true" }
    | { Variables: . }'
}

wait_updated() {
  aws lambda wait function-updated-v2 --function-name "$FUNCTION"
}

# Uploads the build, sets the environment for `domain`, publishes a version, and prints its
# number. Every open PR shares `$LATEST`, so another PR's deploy can change it between these
# steps. The version is published only if `$LATEST` still holds this PR's code and settings
# (checked against its revision id), and the whole thing retries otherwise.
publish() { # db url, domain
  local file="${RUNNER_TEMP:-/tmp}/preview-env.json" attempt sha state rev schema code
  (umask 077 && lambda_env "$1" "$2" >"$file")
  for attempt in 1 2 3 4 5; do
    sha=$(aws lambda update-function-code --function-name "$FUNCTION" \
      --zip-file "fileb://${ZIP}" --query CodeSha256 --output text)
    wait_updated
    aws lambda update-function-configuration --function-name "$FUNCTION" \
      --environment "file://${file}" >/dev/null
    wait_updated

    state=$(aws lambda get-function-configuration --function-name "$FUNCTION" \
      --query '[RevisionId, Environment.Variables.REDIS_SCHEMA, CodeSha256]' --output text)
    read -r rev schema code <<<"$state"
    if [ "$schema" = "$ALIAS" ] && [ "$code" = "$sha" ] &&
      aws lambda publish-version --function-name "$FUNCTION" --revision-id "$rev" \
        --code-sha256 "$sha" --query Version --output text; then
      rm -f "$file"
      return 0
    fi
    echo "Another preview deployed at the same time; retrying (${attempt}/5)" >&2
    sleep $((RANDOM % 10 + 5))
  done
  rm -f "$file"
  echo "Couldn't publish a version for ${ALIAS}" >&2
  return 1
}

# Deletes this PR's published versions that no alias points at. Other PRs' versions are
# left alone: one may be published but not yet behind its alias.
prune_versions() {
  local keep v schema
  keep=" $(aws lambda list-aliases --function-name "$FUNCTION" \
    --query 'Aliases[].FunctionVersion' --output text) "
  for v in $(aws lambda list-versions-by-function --function-name "$FUNCTION" \
    --query 'Versions[?Version!=`$LATEST`].Version' --output text); do
    case "$keep" in *" $v "*) continue ;; esac
    schema=$(aws lambda get-function-configuration --function-name "$FUNCTION" \
      --qualifier "$v" --query 'Environment.Variables.REDIS_SCHEMA' --output text)
    if [ "$schema" = "$ALIAS" ]; then
      aws lambda delete-function --function-name "$FUNCTION" --qualifier "$v" || true
    fi
  done
}

deploy() {
  local id created=false direct url version

  # --- Database: a copy of production, made once per PR ---
  id=$(branch_id)
  if [ -z "$id" ]; then
    id=$(neon -X POST -H "Content-Type: application/json" "${NEON_API}/branches" \
      -d "$(jq -n --arg n "$ALIAS" '{branch: {name: $n}, endpoints: [{type: "read_write"}]}')" \
      | jq -r '.branch.id')
    created=true
  fi
  direct=$(connection_uri "$id")
  echo "::add-mask::${direct}"

  # A new branch's compute can take a few seconds to accept connections.
  for _ in $(seq 30); do
    psql "$direct" -qtAc 'select 1' >/dev/null 2>&1 && break
    sleep 2
  done

  # Migrate the schema the app uses (the role's default is `public`). sqlx keeps its
  # history in that schema's _sqlx_migrations; without one, every migration would run
  # again on tables that already exist, so they're skipped with a warning instead.
  local schema="${APP_DB_SCHEMA:?}" sep='?'
  case "$direct" in *\?*) sep='&' ;; esac
  if [ "$(psql "$direct" -qtAc "select to_regclass('\"${schema}\"._sqlx_migrations') is not null")" = t ]; then
    sqlx migrate run --database-url "${direct}${sep}options=-c%20search_path%3D${schema}"
  else
    echo "::warning::${schema}._sqlx_migrations doesn't exist, so this preview skipped migrations."
  fi

  # Production's admins, passkeys and API tokens must not work on a preview. With no
  # admins left, /admin/setup?token=<ADMIN_SETUP_TOKEN> can register one for this preview.
  if [ "$created" = true ]; then
    if ! psql "$direct" -v ON_ERROR_STOP=1 -q \
      -c "SET search_path TO \"${APP_DB_SCHEMA:?}\"" \
      -c "DELETE FROM passkey" -c "DELETE FROM api_token" -c "DELETE FROM admin_user"; then
      neon -X DELETE "${NEON_API}/branches/${id}" >/dev/null || true
      echo "Couldn't clear the admin rows; deleted the branch so the next run starts over." >&2
      return 1
    fi
  fi

  # --- Lambda: publish this build as a version and point this PR's alias at it ---
  # First deploy: the alias and its URL must exist before DOMAIN can be known.
  if ! aws lambda get-alias --function-name "$FUNCTION" --name "$ALIAS" >/dev/null 2>&1; then
    version=$(publish "$direct" "https://pending.invalid")
    aws lambda create-alias --function-name "$FUNCTION" --name "$ALIAS" \
      --function-version "$version" >/dev/null
  fi
  url=$(aws lambda get-function-url-config --function-name "$FUNCTION" --qualifier "$ALIAS" \
    --query FunctionUrl --output text 2>/dev/null || true)
  if [ -z "$url" ] || [ "$url" = None ]; then
    url=$(aws lambda create-function-url-config --function-name "$FUNCTION" \
      --qualifier "$ALIAS" --auth-type NONE --query FunctionUrl --output text)
    # A public URL needs both statements; the second only allows calls made through it.
    aws lambda add-permission --function-name "$FUNCTION" --qualifier "$ALIAS" \
      --statement-id "${ALIAS}-url" --action lambda:InvokeFunctionUrl --principal '*' \
      --function-url-auth-type NONE >/dev/null
    aws lambda add-permission --function-name "$FUNCTION" --qualifier "$ALIAS" \
      --statement-id "${ALIAS}-invoke" --action lambda:InvokeFunction --principal '*' \
      --invoked-via-function-url >/dev/null
  fi
  url="${url%/}"

  version=$(publish "$direct" "$url")
  aws lambda update-alias --function-name "$FUNCTION" --name "$ALIAS" \
    --function-version "$version" >/dev/null
  prune_versions

  echo "Preview ${ALIAS}: ${url} (version ${version})"
  if [ -n "${GITHUB_OUTPUT:-}" ]; then
    echo "url=${url}" >>"$GITHUB_OUTPUT"
  fi
}

cleanup() {
  local id

  aws lambda delete-function-url-config --function-name "$FUNCTION" --qualifier "$ALIAS" \
    2>/dev/null || true
  aws lambda delete-alias --function-name "$FUNCTION" --name "$ALIAS" 2>/dev/null || true
  prune_versions

  id=$(branch_id)
  if [ -n "$id" ]; then
    neon -X DELETE "${NEON_API}/branches/${id}" >/dev/null
  fi

  # Best effort: the preview Redis database holds nothing that matters.
  if [ -n "${PREVIEW_REDIS_URL:-}" ] && command -v redis-cli >/dev/null; then
    redis-cli -u "$PREVIEW_REDIS_URL" --no-auth-warning --scan --pattern "${ALIAS}:*" \
      | xargs -r -n 100 redis-cli -u "$PREVIEW_REDIS_URL" --no-auth-warning del >/dev/null \
      || echo "Couldn't clear the ${ALIAS}:* Redis keys" >&2
  fi

  echo "Removed preview ${ALIAS}"
}

case "${1:-}" in
  deploy) deploy ;;
  cleanup) cleanup ;;
  *)
    echo "usage: $0 deploy|cleanup" >&2
    exit 2
    ;;
esac
