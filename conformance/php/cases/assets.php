<?php

declare(strict_types=1);

require_once __DIR__ . '/_helpers.php';

// The asset route (HttpConnectionHandler): which files it serves, how it minifies them, and what it refuses.
// `tree` names a directory tree below; each case gets a fresh copy under a throwaway application's base path.

$minified = ['assert' => 'php'];
$statusOnly = ['assert' => 'status'];
$noObfuscate = ['obfuscate' => false];
$asset = fn (string $id, string $uri, array $extra = []) => array_replace(['id' => $id, 'ability' => 'route.assets', 'tree' => 'default',
    'method' => 'GET', 'uri' => $uri, 'config' => $noObfuscate], $extra);

return [
    'description' => 'The asset route: content types, minification, the css and js whitelist, path traversal, symlinks, the configuration keys.',
    'trees' => [
        'default' => [
            'files' => [
                'composer.json' => "{\"name\": \"outside the asset tree\"}\n",
                'secret/secret.css' => ".secret { color: black }\n",
                'storage/assets/private.css' => ".p { color: green }\n",
                'storage/assets/app.js' => "var p = 1;\nvar q = 2;\n",
                'resources/css/app.css' => ".a {\n    color: #aabbcc;\n    margin: 0 0 0 0;\n}\n",
                'resources/css/nested/theme.css' => "@media (min-width: 600px) {\n    .b { color: red !important; }\n}\n",
                'resources/css/a b.css' => ".space { color: red }\n",
                'resources/css/a%20b.css' => ".percent { color: blue }\n",
                'resources/css/target.css'  => ".t { color: teal }\n",
                'resources/css/app.css.bak' => ".bak {}\n",
                'resources/css/empty.css' => '',
                'resources/css/with-semicolon.css' => ".a {\n    color: red\n}\n",
                'resources/css/latin1.css' => ['base64' => base64_encode(".\xe9 { color: red }\n")],
                'resources/css/plain.css' => ".plain { color: black }\n",
                'resources/js/app.js' => "var a = 1;\nfunction f(x) {\n    return x + 1\n}\n",
                'resources/js/app.min.js' => "var a=1;function f(x){return x+1}\n",
                'resources/js/module.mjs' => "export const a = 1;\n",
                'resources/js/with-semicolon.js' => "var a = 1\nvar b = 2\n",
                'resources/js/empty.js' => "\n",
                'resources/notes.txt' => "not an asset\n",
                'resources/views/page.blade.php' => "<html>view</html>\n",
                'resources/.css' => ".dot { color: red }\n",
                'resources/UPPER.CSS' => ".u { color: blue }\n",
                'resources/app.Js' => "var u = 1;\n",
                'resources/archive.css.zip' => "PK\x03\x04 not a stylesheet\n",
                'resources/css/no-extension' => ".n { color: gray }\n",
                'resources/css/trailing-dot.' => ".d { color: silver }\n",
            ],
            'symlinks' => [
                'resources/css/link.css' => 'target.css',
                'resources/css/escape.css' => '../../secret/secret.css',
                'resources/css/loop.css' => 'loop.css',
                'resources/css/dangling.css' => 'missing.css',
                'resources/css/link.txt' => '../../secret/secret.css',
            ],
            'directories' => ['resources/css/dir.css'],
        ],
    ],
    'cases' => [
        // served and minified
        $asset('css-minified', '/_minify/css/app.css', $minified),
        $asset('js-minified', '/_minify/js/app.js', $minified),
        $asset('css-nested', '/_minify/css/nested/theme.css', $minified),
        $asset('js-already-minified', '/_minify/js/app.min.js', $minified),
        $asset('css-empty', '/_minify/css/empty.css', $minified),
        $asset('js-whitespace-only', '/_minify/js/empty.js', $minified),
        $asset('css-latin1-bytes', '/_minify/css/latin1.css', $minified),
        $asset('css-dotfile', '/_minify/.css', $minified),
        $asset('css-uppercase-extension', '/_minify/UPPER.CSS', $minified),
        $asset('js-uppercase-extension', '/_minify/app.Js', $minified),
        $asset('js-insert-semicolon', '/_minify/js/with-semicolon.js', ['config' => $noObfuscate + ['insert_semicolon' => ['js' => true]]] + $minified),
        $asset('css-insert-semicolon', '/_minify/css/with-semicolon.css', ['config' => $noObfuscate + ['insert_semicolon' => ['css' => true]]] + $minified),
        $asset('css-insert-semicolon-false', '/_minify/css/with-semicolon.css', $minified),
        $asset('css-symlink-inside', '/_minify/css/link.css', $minified),
        $asset('css-leading-slash', '//_minify/css/app.css', $statusOnly), // no route matches a path with two leading slashes
        $asset('css-double-slash', '/_minify//css/app.css', $minified),
        $asset('css-dot-segment', '/_minify/./css/app.css', $minified),
        $asset('css-query-string', '/_minify/css/app.css?v=1', $minified),
        $asset('css-decode-space', '/_minify/css/a%20b.css', $minified),
        $asset('css-decode-literal-percent', '/_minify/css/a%2520b.css', $minified),
        $asset('css-encoded-space-name', '/_minify/css/app%20.css', $statusOnly),
        $asset('css-disabled-at-runtime', '/_minify/css/app.css', ['config' => $noObfuscate, 'runtime_config' => ['assets_enabled' => false]] + $minified),
        $asset('js-obfuscate-packs', '/_minify/js/app.js', ['config' => ['obfuscate' => true], 'seed' => 20261205, 'assert' => 'unsupported']),
        $asset('head-request', '/_minify/css/app.css', ['method' => 'HEAD'] + $statusOnly),

        // refused: 404
        $asset('txt-refused', '/_minify/notes.txt', $statusOnly),
        $asset('blade-refused', '/_minify/views/page.blade.php', $statusOnly),
        $asset('mjs-refused', '/_minify/js/module.mjs', $statusOnly),
        $asset('backup-refused', '/_minify/css/app.css.bak', $statusOnly),
        $asset('zip-refused', '/_minify/archive.css.zip', $statusOnly),
        $asset('no-extension-refused', '/_minify/css/no-extension', $statusOnly),
        $asset('trailing-dot-refused', '/_minify/css/trailing-dot.', $statusOnly),
        $asset('missing', '/_minify/css/missing.css', $statusOnly),
        $asset('directory', '/_minify/css', $statusOnly),
        $asset('directory-named-css', '/_minify/css/dir.css', $statusOnly),
        $asset('case-sensitive-name', '/_minify/CSS/APP.CSS', $statusOnly),
        $asset('bare-prefix', '/_minify', $statusOnly),
        $asset('bare-prefix-slash', '/_minify/', $statusOnly),
        $asset('trailing-slash', '/_minify/css/app.css/', $statusOnly),
        $asset('symlink-outside', '/_minify/css/escape.css', $statusOnly),
        $asset('symlink-loop', '/_minify/css/loop.css', $statusOnly),
        $asset('symlink-dangling', '/_minify/css/dangling.css', $statusOnly),
        $asset('symlink-outside-txt', '/_minify/css/link.txt', $statusOnly),
        $asset('outside-storage', '/_minify/secret/secret.css', $statusOnly),
        $asset('storage-asset-not-in-tree', '/_minify/private.css', $statusOnly),

        // path traversal
        $asset('traversal-dot-dot', '/_minify/../composer.json', $statusOnly),
        $asset('traversal-encoded-dot-dot-slash', '/_minify/%2e%2e%2fcomposer.json', $statusOnly),
        $asset('traversal-encoded-slash', '/_minify/..%2Fcomposer.json', $statusOnly),
        $asset('traversal-encoded-dots', '/_minify/%2e%2e/composer.json', $statusOnly),
        $asset('traversal-nested', '/_minify/css/../../composer.json', $statusOnly),
        $asset('traversal-encoded-nested', '/_minify/css%2f..%2f..%2fcomposer.json', $statusOnly),
        $asset('traversal-absolute', '/_minify//secret/secret.css', $statusOnly),
        $asset('traversal-absolute-etc', '/_minify//etc/passwd', $statusOnly),
        $asset('traversal-backslashes', '/_minify/%5C..%5Ccomposer.json', $statusOnly),
        $asset('traversal-backslash-leading', '/_minify/%5Ccss%5Capp.css', $statusOnly),
        $asset('traversal-to-storage', '/_minify/../storage/assets/private.css', $statusOnly),
        $asset('traversal-then-back', '/_minify/css/../css/app.css', $minified),
        $asset('nul-byte', '/_minify/css/app.css%00', $statusOnly),
        $asset('nul-byte-middle', '/_minify/css/app%00.css', $statusOnly),
        $asset('post-method', '/_minify/css/app.css', ['method' => 'POST'] + $statusOnly),
        $asset('invalid-percent', '/_minify/css/app%.css', $statusOnly),

        // configuration
        $asset('route-disabled', '/_minify/css/app.css', ['config' => $noObfuscate + ['assets_enabled' => false]] + $statusOnly),
        $asset('route-custom', '/assets/css/app.css', ['config' => $noObfuscate + ['assets_route' => 'assets']] + $minified),
        $asset('route-custom-old-route', '/_minify/css/app.css', ['config' => $noObfuscate + ['assets_route' => 'assets']] + $statusOnly),
        $asset('route-custom-nested', '/static/assets/css/app.css', ['config' => $noObfuscate + ['assets_route' => 'static/assets']] + $minified),
        $asset('storage-custom', '/_minify/private.css', ['config' => $noObfuscate + ['assets_storage' => 'storage/assets']] + $minified),
        $asset('storage-custom-old-file', '/_minify/css/app.css', ['config' => $noObfuscate + ['assets_storage' => 'storage/assets']] + $statusOnly),
        $asset('storage-trailing-slash', '/_minify/css/app.css', ['config' => $noObfuscate + ['assets_storage' => 'resources/']] + $minified),
        $asset('storage-leading-slash', '/_minify/css/app.css', ['config' => $noObfuscate + ['assets_storage' => '/resources']] + $minified),
        $asset('storage-parent', '/_minify/resources/css/app.css', ['config' => $noObfuscate + ['assets_storage' => '.']] + $minified),
        $asset('storage-missing', '/_minify/css/app.css', ['config' => $noObfuscate + ['assets_storage' => 'nowhere']] + $statusOnly),
    ],
];
