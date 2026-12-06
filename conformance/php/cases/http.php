<?php

declare(strict_types=1);

require_once __DIR__ . '/_helpers.php';

// The middleware in a Laravel application: what is skipped, what is minified, and the headers of the answer.
// `kind` picks the canned route's answer, `middleware` the registered middleware (in registration order),
// `uri` the request. The fixture records status, headers, body, and whether the middleware changed the body.

$all = ['MinifyHtml', 'MinifyCss', 'MinifyJavascript'];
$page = page("<link rel=\"stylesheet\" href=\"a.css\">", "<div class=\"wrap\">\n    <h1>Title</h1>\n    <p>First</p>\n    <!-- a comment -->\n    <p>Second</p>\n</div>\n");
$untouched = ['assert' => 'untouched'];
$minified = ['assert' => 'php'];
$statusOnly = ['assert' => 'status'];
$skip = fn (string $difference) => ['assert' => 'untouched', 'guard' => $difference];

$http = fn (string $id, string $ability, array $extra) => array_replace(['id' => $id, 'ability' => $ability, 'kind' => 'page',
    'middleware' => $all, 'html' => $page], $extra);

$ignored = fn (string $id, string $path, array $patterns, bool $expectUntouched) => $http($id, 'middleware.skip.ignore', [
    'uri' => $path, 'config' => ['ignore' => $patterns],
    'assert' => $expectUntouched ? 'untouched' : 'php',
]);

return [
    'description' => 'The middleware inside a Laravel application: the skip rules, the view data flag, the ignore patterns, statuses and headers.',
    'cases' => [
        $http('page-minified', 'middleware.html', $minified),
        $http('page-laravel10-order', 'middleware.pipeline-order', ['middleware' => ['MinifyCss', 'MinifyJavascript', 'MinifyHtml']] + $minified),
        $http('page-web-group', 'middleware.pipeline-order', ['web_group' => true] + $minified),
        $http('page-html-only', 'middleware.html', ['middleware' => ['MinifyHtml']] + $minified),
        $http('page-javascript-css-only', 'middleware.pipeline-order', ['middleware' => ['MinifyCss', 'MinifyJavascript']] + $untouched),

        $http('json-untouched', 'middleware.skip.json', ['kind' => 'json'] + $untouched),
        $http('file-untouched', 'middleware.skip.file', ['kind' => 'file'] + $untouched),
        $http('download-untouched', 'middleware.skip.file', ['kind' => 'download'] + $untouched),
        $http('stream-untouched', 'middleware.skip.streamed', ['kind' => 'stream'] + $untouched),
        $http('empty-untouched', 'middleware.skip.empty', ['kind' => 'empty'] + $untouched),
        $http('blank-untouched', 'middleware.skip.empty', ['kind' => 'blank'] + $untouched),
        $http('fragment-untouched', 'middleware.skip.valid-html', ['html' => "<div>\n    <p>Just a fragment</p>\n</div>\n"] + $untouched),
        $http('enabled-false', 'middleware.skip.enabled', ['config' => ['enabled' => false]] + $untouched),

        $http('view-minified', 'middleware.html', ['kind' => 'view'] + $minified),
        $http('view-ignore-true', 'middleware.skip.view-data', ['kind' => 'view', 'view_data' => ['ignore_minify' => true]] + $untouched),
        $http('view-ignore-false', 'middleware.skip.view-data', ['kind' => 'view', 'view_data' => ['ignore_minify' => false]] + $minified),
        $http('view-ignore-string', 'middleware.skip.view-data', ['kind' => 'view', 'view_data' => ['ignore_minify' => 'true']] + $minified),
        $http('view-ignore-one', 'middleware.skip.view-data', ['kind' => 'view', 'view_data' => ['ignore_minify' => 1]] + $minified),
        $http('view-ignore-null', 'middleware.skip.view-data', ['kind' => 'view', 'view_data' => ['ignore_minify' => null]] + $minified),
        $http('view-ignore-html-only', 'middleware.html', ['kind' => 'view', 'middleware' => ['MinifyHtml'], 'view_data' => ['ignore_minify' => true]] + $untouched),

        // ignore patterns, as $request->is() matches them: decoded path without its slashes, `*` is a wildcard
        $ignored('ignore-admin-wildcard', '/probe/admin/users', ['admin/*'], false),
        $ignored('ignore-probe-wildcard', '/probe/admin/users', ['probe/admin/*'], true),
        $ignored('ignore-leading-slash', '/probe/admin/users', ['/probe/admin/users'], false),
        $ignored('ignore-exact', '/probe/admin', ['probe/admin'], true),
        $ignored('ignore-encoded-slash', '/probe/a%2Fb', ['probe/a/b'], true),
        $ignored('ignore-decoded-percent', '/probe/a%2Fb', ['probe/a%2Fb'], false),
        $ignored('ignore-case-sensitive', '/probe/Admin', ['probe/admin'], false),
        $ignored('ignore-trailing-slash', '/probe/a/b/', ['probe/a/b'], true),
        $ignored('ignore-two-wildcards', '/probe/download/x/file', ['*/download/*'], true),
        $ignored('ignore-star', '/probe/anything', ['*'], true),
        $ignored('ignore-empty-pattern', '/probe/anything', [''], false),
        $ignored('ignore-empty-list', '/probe/anything', [], false),
        $ignored('ignore-several-patterns', '/probe/x', ['/other', 'probe/x'], true),
        $ignored('ignore-utf8', '/probe/caf%C3%A9/menu', ["probe/caf\xC3\xA9/*"], true),
        $ignored('ignore-utf8-lowercase-escape', '/probe/caf%c3%a9/menu', ["probe/caf\xC3\xA9/*"], true),
        $ignored('ignore-dot-is-literal', '/probe/admin.json', ['probe/admin'], false),
        $http('ignore-root-star', 'middleware.skip.ignore', ['uri' => '/', 'config' => ['ignore' => ['*']]] + $untouched),
        $http('ignore-root-slash', 'middleware.skip.ignore', ['uri' => '/', 'config' => ['ignore' => ['/']]] + $untouched),
        $http('ignore-root-slash-star', 'middleware.skip.ignore', ['uri' => '/', 'config' => ['ignore' => ['/*']]] + $untouched),
        $http('ignore-root-empty', 'middleware.skip.ignore', ['uri' => '/', 'config' => ['ignore' => ['']]] + $minified),
        $http('ignore-query-string', 'middleware.skip.ignore', ['uri' => '/probe?x=1', 'config' => ['ignore' => ['probe']]] + $untouched),

        // status and method
        $http('head-request', 'middleware.html', ['method' => 'HEAD'] + $statusOnly),
        $http('status-201', 'middleware.html', ['status' => 201] + $minified),
        $http('status-204', 'middleware.skip.empty', ['status' => 204] + $untouched),
        $http('status-206-partial', 'guard.integrity-headers', ['status' => 206, 'headers' => ['Content-Range' => 'bytes 0-50/100']] + $skip('D12')),
        $http('status-304', 'middleware.skip.empty', ['status' => 304] + $untouched),
        $http('redirect-minified', 'middleware.html', ['kind' => 'redirect', 'assert' => 'changed']),

        // headers: PHP minifies all of these; the port skips them (guard D12)
        $http('header-etag', 'guard.integrity-headers', ['headers' => ['ETag' => '"abc123"']] + $skip('D12')),
        $http('header-content-md5', 'guard.integrity-headers', ['headers' => ['Content-MD5' => 'Q2hlY2sgSW50ZWdyaXR5IQ==']] + $skip('D12')),
        $http('header-content-digest', 'guard.integrity-headers', ['headers' => ['Content-Digest' => 'sha-256=:AAAAAAAA:']] + $skip('D12')),
        $http('header-repr-digest', 'guard.integrity-headers', ['headers' => ['Repr-Digest' => 'sha-256=:AAAAAAAA:']] + $skip('D12')),
        $http('header-digest', 'guard.integrity-headers', ['headers' => ['Digest' => 'sha-256=:AAAAAAAA:']] + $skip('D12')),
        $http('header-content-range', 'guard.integrity-headers', ['headers' => ['Content-Range' => 'bytes 0-50/100']] + $skip('D12')),
        $http('header-trailer', 'guard.integrity-headers', ['headers' => ['Trailer' => 'X-Checksum']] + $skip('D12')),
        $http('header-content-encoding', 'guard.integrity-headers', ['headers' => ['Content-Encoding' => 'gzip']] + $skip('D12')),
        $http('header-csp-hash', 'guard.integrity-headers', ['headers' => ['Content-Security-Policy' => "script-src 'sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA='"]] + $skip('D12')),
        $http('header-csp-without-hash', 'middleware.html', ['headers' => ['Content-Security-Policy' => "script-src 'self' 'nonce-abc'"]] + $minified),
        $http('header-content-type-plain', 'guard.integrity-headers', ['headers' => ['Content-Type' => 'text/plain']] + $skip('D12')),
        $http('header-content-type-json', 'guard.integrity-headers', ['headers' => ['Content-Type' => 'application/json']] + $skip('D12')),
        $http('header-content-type-html-charset', 'middleware.html', ['headers' => ['Content-Type' => 'text/html; charset=iso-8859-1']] + $minified),
        $http('header-content-disposition', 'guard.integrity-headers', ['headers' => ['Content-Disposition' => 'attachment; filename="page.html"']] + $skip('D12')),
        $http('header-cache-control', 'middleware.html', ['headers' => ['Cache-Control' => 'no-cache, no-store']] + $minified),
    ],
];
