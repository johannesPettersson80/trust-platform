#!/usr/bin/env bash
# Pulls the Docker image that cross builds each TARGET in: `ci_pull_cross_image.sh TARGET...`.
#
# cross pulls its image on first use, once, with no retry. On 2 December 2026, during GitHub's
# outage of Actions, Release / Build (x86_64-unknown-linux-gnu) failed twice because docker could
# not pull ghcr.io/cross-rs/x86_64-unknown-linux-gnu:0.2.5 (checklist W59). So the image of the
# installed cross version is pulled first, with three attempts 15 and 30 seconds apart, and cross
# then finds it.
set -euo pipefail

if [ "$#" -eq 0 ]; then
  echo "usage: ci_pull_cross_image.sh TARGET..." >&2
  exit 2
fi

version=$(cross --version 2>/dev/null | awk 'NR == 1 && $1 == "cross" { print $2 }')
if [ -z "$version" ]; then
  echo "ci_pull_cross_image: cannot read the installed cross version" >&2
  exit 1
fi

for target in "$@"; do
  image="ghcr.io/cross-rs/${target}:${version}"
  attempt=1
  until docker pull "$image"; do
    if [ "$attempt" -eq 3 ]; then
      echo "ci_pull_cross_image: could not pull $image in 3 attempts" >&2
      exit 1
    fi
    echo "ci_pull_cross_image: pulling $image failed (attempt $attempt of 3)" >&2
    sleep $((attempt * 15))
    attempt=$((attempt + 1))
  done
done
