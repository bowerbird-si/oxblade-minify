<?php

declare(strict_types=1);

require_once __DIR__ . '/_helpers.php';

// minify($file): the URL of the asset route, or an exception.

$helper = fn (string $id, string $file, array $extra = []) => ['id' => $id, 'ability' => 'helper.minify', 'tree' => 'helper',
    'file' => $file] + $extra;

return [
    'description' => 'The minify() helper: the URLs it builds and the exceptions it throws.',
    'trees' => [
        'helper' => [
            'files' => [
                'resources/css/app.css' => ".a { color: red }\n",
                'resources/css/nested/theme.css' => ".b { color: blue }\n",
                'resources/js/app.js' => "var a = 1;\n",
                'resources/notes.txt' => "not an asset\n",
                'resources/views/page.blade.php' => "<html>view</html>\n",
                'storage/assets/private.css' => ".p { color: green }\n",
            ],
            'directories' => ['resources/css'],
        ],
    ],
    'cases' => [
        $helper('leading-slash', '/css/app.css'),
        $helper('no-slash', 'css/app.css'),
        $helper('nested', '/css/nested/theme.css'),
        $helper('many-leading-slashes', '///css/app.css'),
        $helper('leading-backslashes', '\\\\css\\app.css'),
        $helper('javascript', '/js/app.js'),
        $helper('missing', '/css/missing.css'),
        $helper('missing-nested', '/nope/x.css'),
        $helper('directory', '/css'),
        $helper('directory-with-slash', '/css/'),
        $helper('not-an-asset', '/notes.txt'),
        $helper('view-file', '/views/page.blade.php'),
        $helper('empty', ''),
        $helper('dot-segments', '/css/../css/app.css'),
        $helper('outside-storage', '/../storage/assets/private.css'),
        $helper('custom-route', '/css/app.css', ['config' => ['assets_route' => 'assets']]),
        $helper('custom-storage', '/private.css', ['config' => ['assets_storage' => 'storage/assets']]),
        $helper('assets-disabled', '/css/app.css', ['config' => ['assets_enabled' => false]]),
        $helper('assets-disabled-missing-file', '/css/missing.css', ['config' => ['assets_enabled' => false]]),
    ],
];
