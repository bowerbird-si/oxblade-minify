# oxblade-minify

Minify HTML responses, inline CSS and inline JavaScript, and serve minified stylesheets and scripts, in a Laravel for Rust application.

Rust port of [`fahlisaputra/laravel-minify`](https://github.com/fahlisaputra/laravel-minify). Three middleware shrink every HTML response, and one route serves the `.css` and `.js` files of a directory minified. The tests compare the port with fixtures that the PHP package itself generates. Where PHP's minifier damages a page, the port keeps the page intact; [Differences from PHP](differences.md) lists each case.

## Start

| If you want to… | Read |
| --- | --- |
| Install the package and minify your first response | [Getting started](getting-started.md) |

## Responses and assets

| If you want to… | Read |
| --- | --- |
| Know what the middleware change and what they leave alone | [Responses](responses.md) |
| Serve minified stylesheets and scripts, and link them from a template | [Assets](assets.md) |

## Configuration and help

| If you want to… | Read |
| --- | --- |
| Set a key, an environment variable or a limit | [Configuration](configuration.md) |
| Fix a page that isn't minified, a changed layout or a failing asset | [Troubleshooting](troubleshooting.md) |
| Know what the package promises about untrusted input | [Security](security.md) |

## Recipes and migration

| If you want to… | Read |
| --- | --- |
| Copy a worked and tested example | [Cookbook](cookbook.md) |
| Move code from the PHP package | [Migrating from PHP](migrating-from-php.md) |
| See where the port differs from PHP, and why | [Differences from PHP](differences.md) |

Community package, not affiliated with Laravel.
