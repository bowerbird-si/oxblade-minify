<?php

declare(strict_types=1);

require_once __DIR__ . '/_helpers.php';

// The three middleware over a whole response, in the given registration order (the last one answers first).
// The guard numbers are those of design/PLAN.md, section 4.

$all = ['stages' => ['MinifyHtml', 'MinifyCss', 'MinifyJavascript']];
$l10 = ['stages' => ['MinifyCss', 'MinifyJavascript', 'MinifyHtml']];
$php = ['policy' => 'php'];
$safe = ['policy' => 'safe'];
$blocks = "<div class=\"wrap\">\n    <h1>Title</h1>\n    <p>First</p>\n    <p>Second</p>\n</div>\n";
$css = "\n        body {\n            color: #336699;\n            margin: 0 0 0 0;\n        }\n";
$js = "\n        var a = 1;\n        var b = 2;\n        function hello(name) {\n            console.log(\"Hello \" + name)\n        }\n";

return [
    'description' => 'The middleware over whole responses: every documented registration order, every subset, the options and the guards.',
    'cases' => [
        // orders and subsets, with a block-only page whose bytes round-trip through PHP's DOM
        ['id' => 'order-laravel11', 'ability' => 'middleware.pipeline-order'] + $all + $php + [
            'html' => page("<link rel=\"stylesheet\" href=\"a.css\">", $blocks),
        ],
        ['id' => 'order-laravel10', 'ability' => 'middleware.pipeline-order'] + $l10 + $php + [
            'html' => page("<link rel=\"stylesheet\" href=\"a.css\">", $blocks),
        ],
        ['id' => 'only-html', 'ability' => 'middleware.html'] + ['stages' => ['MinifyHtml']] + $php + [
            'html' => page("", "<div>\n    <p>First</p>\n    <!-- a comment -->\n    <p>Second</p>\n</div>\n"),
        ],
        ['id' => 'only-css', 'ability' => 'middleware.css'] + ['stages' => ['MinifyCss']] + $php + [
            'html' => page("<style>" . $css . "</style>", "<div>\n    <p>Text</p>\n</div>\n"),
        ],
        ['id' => 'only-javascript', 'ability' => 'middleware.javascript'] + ['stages' => ['MinifyJavascript']] + $php + [
            'html' => page("<script>" . $js . "</script>", "<div>\n    <p>Text</p>\n</div>\n"),
        ],
        ['id' => 'html-css', 'ability' => 'middleware.pipeline-order'] + ['stages' => ['MinifyHtml', 'MinifyCss']] + $php + [
            'html' => page("<style>" . $css . "</style>", "<div>\n    <p>Text</p>\n</div>\n"),
        ],
        ['id' => 'html-javascript', 'ability' => 'middleware.pipeline-order'] + ['stages' => ['MinifyHtml', 'MinifyJavascript']] + $php + [
            'html' => page("<script>" . $js . "</script>", "<div>\n    <p>Text</p>\n</div>\n"),
        ],
        ['id' => 'css-javascript', 'ability' => 'middleware.pipeline-order'] + ['stages' => ['MinifyCss', 'MinifyJavascript']] + $php + [
            'html' => page("<style>" . $css . "</style><script>" . $js . "</script>", "<div>\n    <p>Text</p>\n</div>\n"),
        ],
        ['id' => 'javascript-css', 'ability' => 'middleware.pipeline-order'] + ['stages' => ['MinifyJavascript', 'MinifyCss']] + $php + [
            'html' => page("<style>" . $css . "</style><script>" . $js . "</script>", "<div>\n    <p>Text</p>\n</div>\n"),
        ],
        ['id' => 'html-first-then-javascript-css', 'ability' => 'middleware.pipeline-order']
            + ['stages' => ['MinifyJavascript', 'MinifyCss', 'MinifyHtml']] + $php + [
            'html' => page("<style>" . $css . "</style><script>" . $js . "</script>", "<div>\n    <p>Text</p>\n</div>\n"),
        ],
        ['id' => 'same-output-block-page-safe-policy', 'ability' => 'guard.inline-whitespace'] + $all + $safe + [
            'html' => page("<style>" . $css . "</style><script>" . $js . "</script>", $blocks),
        ],

        // options
        ['id' => 'insert-semicolon-javascript', 'ability' => 'config.insert-semicolon-js'] + $all + $php + [
            'html' => page("<script>\n        var a = 1\n        var b = 2\n    </script>", "<p>Text</p>\n"),
            'config' => ['insert_semicolon' => ['js' => true]],
        ],
        ['id' => 'insert-semicolon-css-true', 'ability' => 'config.insert-semicolon-css'] + $all + $php + [
            'html' => page("<style>\n        .a {\n            color: red\n        }\n    </style>", "<p>Text</p>\n"),
            'config' => ['insert_semicolon' => ['css' => true]],
        ],
        ['id' => 'insert-semicolon-css-false-no-difference', 'ability' => 'config.insert-semicolon-css'] + $all + $php + [
            'html' => page("<style>\n        .a {\n            color: red\n        }\n    </style>", "<p>Text</p>\n"),
            'config' => ['insert_semicolon' => ['css' => false]],
        ],
        ['id' => 'enabled-false', 'ability' => 'middleware.skip.enabled'] + $all + $php + [
            'html' => page("<style>" . $css . "</style><script>" . $js . "</script>", "<div>\n    <p>Text</p>\n</div>\n"),
            'config' => ['enabled' => false],
        ],
        ['id' => 'skip-ld-json-false', 'ability' => 'config.skip-ld-json'] + $all + $php + [
            'html' => page("<script type=\"application/ld+json\">\n        {\"@context\": \"https://schema.org\", \"@type\": \"Organization\", \"name\": \"Org  Ltd\"}\n    </script>", "<p>Text</p>\n"),
            'config' => ['skip_ld_json' => false],
        ] + guard('D5', "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Demo</title><script type=\"application/ld+json\">{\"@context\":\"https://schema.org\",\"@type\":\"Organization\",\"name\":\"Org  Ltd\"}</script></head><body><p>Text</p></body></html>"),

        // directives
        ['id' => 'directives-off', 'ability' => 'directives.replace'] + $all + $php + [
            'html' => page("", "<div data-x=\"@vite\">\n    <p>@click and @media</p>\n</div>\n"),
        ],
        ['id' => 'directives-default-map', 'ability' => 'config.directives'] + $all + $php + [
            'html' => page("", "<div data-x=\"@vite\">\n    <p>@click and @media (min-width: 600px)</p>\n</div>\n"),
            'config' => ['enable_directive_replacement' => true],
        ],
        ['id' => 'directives-keep', 'ability' => 'config.keep-directives'] + $all + $php + [
            'html' => page("", "<div>\n    <p>@vite('resources/js/app.js') and @click</p>\n</div>\n"),
            'config' => ['enable_directive_replacement' => true],
        ],
        ['id' => 'directives-custom-map', 'ability' => 'config.directives'] + $all + $php + [
            'html' => page("", "<div>\n    <p>x-wire:click</p>\n    <p>@vite('a')</p>\n</div>\n"),
            'config' => ['enable_directive_replacement' => true, 'directives' => ['x-wire:' => 'wire:'], 'keep_directives' => []],
        ],
        ['id' => 'directives-head-untouched', 'ability' => 'directives.replace'] + $all + $php + [
            'html' => page("<script>\n        var a = '@click';\n    </script>", "<p>@click</p>\n"),
            'config' => ['enable_directive_replacement' => true],
        ],

        // directive replacement: PHP explodes on the lowercase `<body` substring. An uppercase `<BODY>` leaves
        // no second part and the middleware throws; a second `<body`, even inside a script string, is where
        // the part it keeps ends (D15)
        ['id' => 'guard-directives-uppercase-body', 'ability' => 'guard.directive-truncation'] + $all + $php + [
            'html' => str_replace('<body>', '<BODY>', page("", "<div>\n    @click\n</div>\n")),
            'config' => ['enable_directive_replacement' => true],
        ] + guard('D15', "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Demo</title></head><BODY><div>x-on:click</div></body></html>", ['throws' => true]),
        ['id' => 'guard-directives-second-body', 'ability' => 'guard.directive-truncation'] + $all + $php + [
            'html' => page("<script>\n        var a = '<body>';\n    </script>", "<p>@click</p>\n"),
            'config' => ['enable_directive_replacement' => true],
        ] + guard('D15', "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Demo</title><script>var a='<body>';</script></head><body><p>x-on:click</p></body></html>"),

        // ignored elements and script types
        ['id' => 'ignored-style-and-script', 'ability' => 'middleware.ignore-attribute'] + $all + $php + [
            'html' => page("<style ignore--minify>\n        .x {   color : red;  }\n    </style>", "<div>\n    <script ignore--minify>\n        var keep = \"a  b\";\n    </script>\n    <p>Text</p>\n</div>\n"),
        ],
        ['id' => 'empty-style-and-script', 'ability' => 'middleware.html'] + $all + $php + [
            'html' => page("<style>\n    </style><script>\n\n    </script><script src=\"app.js\"></script>", "<p>Text</p>\n"),
        ],
        ['id' => 'ld-json-skipped-html-first', 'ability' => 'middleware.skip.ld-json'] + $l10 + $php + [
            'html' => page("<script type=\"application/ld+json\">\n        {\"@context\": \"https://schema.org\", \"@type\": \"Organization\"}\n    </script>", "<p>Text</p>\n"),
        ],
        ['id' => 'ld-json-type-case', 'ability' => 'middleware.skip.ld-json'] + $l10 + $php + [
            'html' => page("<script type=\"APPLICATION/LD+JSON\">\n        {\"@context\": \"https://schema.org\"}\n    </script>", "<p>Text</p>\n"),
        ],
        ['id' => 'module-script', 'ability' => 'middleware.javascript'] + $all + $php + [
            'html' => page("<script type=\"module\">\n        import x from \"./x.js\";\n        console.log(x);\n    </script>", "<p>Text</p>\n"),
        ],
        ['id' => 'javascript-mime-types', 'ability' => 'middleware.javascript'] + $all + $php + [
            'html' => page("<script type=\"text/javascript\">\n        var a = 1;\n    </script><script type=\"application/javascript\">\n        var b = 2;\n    </script>", "<p>Text</p>\n"),
        ],

        // guards: the port's output is given; PHP's is the evidence
        ['id' => 'guard-ignored-script-without-style', 'ability' => 'guard.ignored-script'] + $all + $php + [
            'html' => page("", "<div>\n    <script ignore--minify>\n        var keep = \"a  b\";\n    </script>\n    <p>Text</p>\n</div>\n"),
        ] + guard('D6', "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Demo</title></head><body><div><script ignore--minify>\n        var keep = \"a  b\";\n    </script><p>Text</p></div></body></html>"),
        ['id' => 'guard-ld-json-collapsed', 'ability' => 'guard.ld-json'] + $all + $php + [
            'html' => page("<script type=\"application/ld+json\">\n        {\"name\": \"Org  Ltd\", \"url\": \"https://example.com/a  b\"}\n    </script>", "<p>Text</p>\n"),
        ] + guard('D4', "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Demo</title><script type=\"application/ld+json\">\n        {\"name\": \"Org  Ltd\", \"url\": \"https://example.com/a  b\"}\n    </script></head><body><p>Text</p></body></html>"),
        ['id' => 'guard-script-not-javascript', 'ability' => 'guard.script-types'] + $all + $php + [
            'html' => page("<script type=\"application/json\" id=\"data\">\n        {\"a\": \"b  c\"}\n    </script><script type=\"importmap\">\n        { \"imports\": { \"a\": \"./a.js\" } }\n    </script><script type=\"text/x-template\" id=\"tpl\">\n        <div>  {{x}}  </div>\n    </script>", "<p>Text</p>\n"),
        ] + guard('D19', "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Demo</title><script type=\"application/json\" id=\"data\">\n        {\"a\": \"b  c\"}\n    </script><script type=\"importmap\">\n        { \"imports\": { \"a\": \"./a.js\" } }\n    </script><script type=\"text/x-template\" id=\"tpl\">\n        <div>  {{x}}  </div>\n    </script></head><body><p>Text</p></body></html>"),
        ['id' => 'guard-literal-collapsed', 'ability' => 'guard.inline-literals'] + $all + $php + [
            'html' => page("<script>\n        var a = 1;\n        var s = 'a  b';\n        document.write(\"<div>  <span>x</span></div>\");\n    </script><style>\n        .a::before { content: \"a  b\"; }\n        .b { grid-template-columns: repeat( 2 , 1fr ); }\n    </style>", "<p>Text</p>\n"),
        ] + guard('D5', "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Demo</title><script>var a=1;var s='a  b';document.write(\"<div>  <span>x</span></div>\");</script><style>.a::before{content:\"a  b\"}.b{grid-template-columns:repeat(2,1fr)}</style></head><body><p>Text</p></body></html>"),
        ['id' => 'guard-inline-css-selector-broken', 'ability' => 'guard.inline-css-semicolon'] + $all + $php + [
            'html' => page("<style>\n        a:hover,\n        a:focus {\n            color: red;\n        }\n        .b {\n            color: red; /* primary */\n            margin: 0;\n        }\n    </style>", "<p>Text</p>\n"),
        ] + guard('D18', "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Demo</title><style>a:hover,a:focus{color:red}.b{color:red;margin:0}</style></head><body><p>Text</p></body></html>"),
        ['id' => 'guard-pre-in-page', 'ability' => 'guard.pre-textarea'] + $all + $php + [
            'html' => page("", "<div>\n    <pre>\n  keep   me\n    here\n</pre>\n    <textarea>\n  a\n   b\n</textarea>\n</div>\n"),
        ] + guard('D2', "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Demo</title></head><body><div><pre>\n  keep   me\n    here\n</pre><textarea>\n  a\n   b\n</textarea></div></body></html>"),
        ['id' => 'guard-comment-glue', 'ability' => 'guard.comment-glue'] + $all + $php + [
            'html' => page("", "<div>\n    <p>Hello <!-- name --> world</p>\n    <span>a</span> <!-- c --> <span>b</span>\n</div>\n"),
        ] + guard('D3', "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Demo</title></head><body><div><p>Hello world</p><span>a</span> <span>b</span></div></body></html>"),
        ['id' => 'guard-kept-comments', 'ability' => 'guard.kept-comments'] + $all + $safe + [
            'html' => page("", "<div>\n    <!-- between blocks -->\n    <p>a</p>\n    <p>b <!-- inline --> c</p>\n</div>\n"),
            'config' => ['remove_comments' => false],
        ] + guard('D22', "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Demo</title></head><body><div><!-- between blocks --><p>a</p><p>b <!-- inline --> c</p></div></body></html>"),
        ['id' => 'guard-inline-whitespace', 'ability' => 'guard.inline-whitespace'] + $all + $safe + [
            'html' => page("", "<nav>\n    <a href=\"/a\">A</a>\n    <a href=\"/b\">B</a>\n    <span> x </span>\n</nav>\n<img src=\"a.png\">\n<img src=\"b.png\">\n"),
        ] + guard('D17', "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Demo</title></head><body><nav><a href=\"/a\">A</a> <a href=\"/b\">B</a> <span> x </span></nav><img src=\"a.png\"> <img src=\"b.png\"></body></html>"),
        ['id' => 'inline-whitespace-php-policy', 'ability' => 'guard.inline-whitespace'] + $all + $php + [
            'html' => page("", "<nav>\n    <a href=\"/a\">A</a>\n    <a href=\"/b\">B</a>\n    <span> x </span>\n</nav>\n<img src=\"a.png\">\n<img src=\"b.png\">\n"),
        ],
        ['id' => 'guard-attribute-value-whitespace', 'ability' => 'guard.attribute-values'] + $all + $php + [
            'html' => page("", "<div title=\"a  b\">\n    <p>Text</p>\n</div>\n"),
        ] + guard('D11', "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Demo</title></head><body><div title=\"a  b\"><p>Text</p></div></body></html>"),
        ['id' => 'guard-ignored-attribute-case', 'ability' => 'middleware.ignore-attribute'] + $all + $php + [
            'html' => page("<style IGNORE--MINIFY>\n        .x {   color : red;  }\n    </style>", "<p>Text</p>\n"),
        ] + guard('D1', "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>Demo</title><style IGNORE--MINIFY>\n        .x {   color : red;  }\n    </style></head><body><p>Text</p></body></html>"),
        ['id' => 'guard-not-dom-stable', 'ability' => 'guard.dom-round-trip'] + $all + $php + [
            'html' => "<!DOCTYPE html>\n<HTML LANG=\"en\">\n<HEAD>\n    <TITLE>Café — ünïcode 😀</TITLE>\n</HEAD>\n<BODY>\n    <br/>\n    <img src=\"x.png\" alt=\"é\"/>\n    <button @click=\"go()\">Go</button>\n    <video>\n        <source src=\"a.mp4\" type=\"video/mp4\">\n    </video>\n    <svg viewBox=\"0 0 10 10\"><path d=\"M0 0\"/></svg>\n    <p>a &lt; b &amp; c</p>\n</BODY>\n</HTML>\n",
        ] + guard('D1', "<!DOCTYPE html><HTML LANG=\"en\"><HEAD><TITLE>Café — ünïcode 😀</TITLE></HEAD><BODY><br/>"
            . "<img src=\"x.png\" alt=\"é\"/><button @click=\"go()\">Go</button><video><source src=\"a.mp4\" type=\"video/mp4\">"
            . "</video><svg viewBox=\"0 0 10 10\"><path d=\"M0 0\"/></svg><p>a &lt; b &amp; c</p></BODY></HTML>"),
        ['id' => 'obfuscate-packs-scripts', 'ability' => 'middleware.obfuscate'] + $all + $php + [
            'html' => page("<script>\n        var a = 1;\n    </script>", "<p>Text</p>\n"),
            'config' => ['obfuscate' => true], 'seed' => 20261205, 'assert' => 'unsupported',
        ],

        // responses that aren't a full document
        ['id' => 'fragment-not-minified', 'ability' => 'middleware.skip.valid-html'] + $all + $php + ['html' => "<div>\n    <p>Just a fragment</p>\n</div>\n"],
        ['id' => 'missing-head', 'ability' => 'middleware.skip.valid-html'] + $all + $php + [
            'html' => "<html>\n<body>\n    <p>No head</p>\n</body>\n</html>\n",
        ],
        ['id' => 'head-after-body', 'ability' => 'middleware.skip.valid-html'] + $all + $php + [
            'html' => "<html>\n<body>\n    <p>Body first</p>\n</body>\n<head>\n    <title>x</title>\n</head>\n</html>\n",
        ],
        ['id' => 'uppercase-tags-valid', 'ability' => 'middleware.skip.valid-html'] + $all + $php + [
            'html' => "<HTML>\n<HEAD>\n    <TITLE>x</TITLE>\n</HEAD>\n<BODY>\n    <P>y</P>\n</BODY>\n</HTML>\n",
        ] + guard('D1', "<HTML><HEAD><TITLE>x</TITLE></HEAD><BODY><P>y</P></BODY></HTML>"),
        ['id' => 'attributes-on-html-tags', 'ability' => 'middleware.skip.valid-html'] + $all + $php + [
            'html' => "<html lang=\"en\" dir=\"ltr\">\n<head profile=\"x\">\n    <title>t</title>\n</head>\n<body class=\"a\">\n    <p>y</p>\n</body>\n</html>\n",
        ],
        ['id' => 'empty-response', 'ability' => 'middleware.skip.empty'] + $all + $php + ['html' => '', 'assert' => 'untouched'],
        ['id' => 'whitespace-response', 'ability' => 'middleware.skip.empty'] + $all + $php + ['html' => "\n  \n", 'assert' => 'untouched'],
    ],
];
