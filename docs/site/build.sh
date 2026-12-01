#!/usr/bin/env bash
# Build the documentation site that .github/workflows/docs.yml publishes to
# GitHub Pages.
#
#   docs/site/build.sh OUT_DIR [BASE_PATH]
#
# OUT_DIR    where to write the site (created; must not already exist)
# BASE_PATH  the URL path the site is served under, with leading and trailing
#            slashes (default "/"). On a project Pages site it is
#            "/<repo>/"; the workflow passes the value GitHub reports.
#
# Needs mdbook and mdbook-mermaid on PATH, and cargo to generate the OpenAPI
# document. Set OPENAPI_JSON to a pre-generated file to skip cargo, or
# SKIP_OPENAPI=1 to publish an empty placeholder (for checking the books only).
#
# Publishes the books written for people who use Dapple Core. The internals
# book (journey-builder-guide) is for contributors and stays in the repo.
set -euo pipefail

out=${1:?usage: build.sh OUT_DIR [BASE_PATH]}
base=${2:-/}
[[ $base == /* && $base == */ ]] || { echo "BASE_PATH must start and end with /" >&2; exit 2; }
[[ ! -e $out ]] || { echo "$out already exists" >&2; exit 2; }

repo=$(cd "$(dirname "$0")/../.." && pwd)
mkdir -p "$out"
out=$(cd "$out" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# Each book is published under its directory name, so the relative links
# between books work on the site exactly as they do in the repository.
books=(api-consumer-guide external-api-consumer-guide journey-planner-guide)

for book in "${books[@]}"; do
  path=$book
  echo "== book: $book -> ${base}${path}/"
  # site-url only affects the 404 page's links; the books' own book.toml
  # values are left alone for other hosts.
  MDBOOK_OUTPUT__HTML__SITE_URL="${base}${path}/" \
    mdbook build "$repo/docs/books/$book" -d "$work/$book"
  # With more than one backend configured, mdbook writes HTML to html/.
  if [[ -d $work/$book/html ]]; then
    cp -R "$work/$book/html" "$out/$path"
  else
    cp -R "$work/$book" "$out/$path"
  fi
done

echo "== API reference"
mkdir -p "$out/api-reference"
cp "$repo/docs/site/api-reference/index.html" "$out/api-reference/"
if [[ ${SKIP_OPENAPI:-} == 1 ]]; then
  echo '{}' > "$out/api-reference/openapi.json"
elif [[ -n ${OPENAPI_JSON:-} ]]; then
  cp "$OPENAPI_JSON" "$out/api-reference/openapi.json"
else
  (cd "$repo" && SQLX_OFFLINE=true cargo run -q --locked -p dapple-prompt-api --bin dapple-admin -- openapi) \
    > "$out/api-reference/openapi.json"
fi

echo "== landing page"
cp "$repo/docs/site/index.html" "$out/"
cp "$repo/docs/service/landing/logo.svg" "$out/"
# Serve files as-is; don't run them through Jekyll.
touch "$out/.nojekyll"

echo "== done: $out"
