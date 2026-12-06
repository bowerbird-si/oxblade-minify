#!/usr/bin/env sh
# Regenerates conformance/cases and conformance/fixtures from fahlisaputra/laravel-minify itself. Run through
# `scripts/kit parity regenerate`, which uses the PHP image pinned in parity.toml.
set -eu
cd "$(dirname "$0")/php"
composer install --no-interaction --no-progress --quiet
php export.php
php generate.php
