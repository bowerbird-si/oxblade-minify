<?php

declare(strict_types=1);

require_once __DIR__ . '/_helpers.php';

// CSS::replace($value, $allowInsertSemicolon).

$semi = fn (bool $insert) => ['insert_semicolon' => $insert];

return [
    'description' => 'CSS::replace on stylesheets: every rule of the eleven passes, with and without the semicolon inserter.',
    'cases' => [
        css_case('basic', <<<'CSS'
            body {
                font-family: 'Figtree', sans-serif;
                color: #336699;
                background-position: 0;
                margin: 0 0 0 0;
            }
            /* a comment */
            .a { border: none; }
            @media (min-width: 600px) {
                .b { color: red !important; }
            }
            CSS),
        css_case('empty', ''),
        css_case('whitespace-only', "  \n\t \r\n"),
        css_case('no-final-newline', '.a { color: red }'),
        css_case('tabs', "\t.a\t{\t\tcolor\t:\tred\t;\t}\t\n"),
        css_case('crlf', ".a {\r\n  color: red;\r\n}\r\n"),
        css_case('lone-cr', ".a {\r  color: red;\r}\r"),
        css_case('form-feed', ".a {\f  color: red;\f}\f"),
        css_case('vertical-tab', ".a {\v  color: red;\v}\v"),

        // comments
        css_case('comment-block-removed', "/*! first */ .a{color:red} /* gone */\n.b{color:blue} /* mid\nline */\n"),
        css_case('comment-bang-kept', "/*! preserved */ .a{color:red}\n/*!* nested stars ** */ .b{}\n"),
        css_case('comment-cc-kept', "/*@cc_on kept */ .a{color:red}\n"),
        css_case('comment-bang-after-ws', ".a { color: red /*! keep */; }\n.b { /* remove */ color: blue /*@cc_on keep*/; }\n"),
        css_case('comment-unterminated', ".a { color: red; }\n/* never closed .b { color: blue }\n"),
        css_case('comment-with-quotes', "/* \"not a string\" 'neither' */ .a { color: red }\n"),
        css_case('comment-between-selector-and-block', ".a\n/* c */\n{\n  color: red\n}\n"),
        css_case('comment-only', "/* just a comment */\n"),
        css_case('comment-two-adjacent', "/* a *//* b */ .a{color:red}\n"),
        css_case('comment-leading-trailing', "  /* lead */ .a{color:red} /* trail */  \n"),

        // strings
        css_case('string-double', ".a::before { content: \"a; } b\"; }\n"),
        css_case('string-single', ".a::before { content: 'a; } b'; }\n"),
        css_case('string-single-word', ".a::after { content: \"hello\"; }\n.b::before { content: 'x'; }\n.c::after { content:\"hello\"; }\n"),
        css_case('string-font-family', "body { font-family: \"Open Sans\", 'Helvetica Neue', Arial, sans-serif; }\n.h { font-family: 'Lato'; }\n.g { font-family: \"Open-Sans\"; }\n"),
        css_case('string-escapes', ".a { content: 'a\\\\b'; font-family: \"x\\\\y\"; content: \"q\\\"z\"; }\n",
            guard('D10', ".a{content:'a\\\\b';font-family:\"x\\\\y\";content:\"q\\\"z\"}")),
        css_case('string-unterminated', ".a { font-family: \"Open Sans;color:red}\n.b { color: blue; }\n"),
        css_case('string-comment-lookalike', ".a::before { content: \"/* not a comment */\"; }\n.b::after { content: 'url(x.png)'; }\n"),
        css_case('string-content-brace', ".x::before { content: \"} { /* x */\"; }\n.b { content: \"{\"; }\n.c { content: \"\"; }\n"),
        css_case('string-unicode', ".a::before { content: \"é — 😀 ü\"; }\n/* ü comment */\n"),

        // whitespace
        css_case('ws-descendant-combinators', "div > p + span ~ a , b\n{\n  color : red ;\n}\n"),
        css_case('ws-runs-before-digits', ".a { margin: 3px  10px   0   20px; }\n.b { padding: 1px 2px; }\n.c { margin: 0   auto; }\n"),
        css_case('ws-tab-before-digit', ".a{margin:\t10px}\n"),
        css_case('ws-newline-before-digit', ".a{margin:\n10px}\n"),
        css_case('ws-runs-between-letters', ".a\n  .b\n{\tcolor\n:\nred\n}\n"),
        css_case('ws-around-brackets', ".a{transform:translate( 10px , 20px ) ;}\n.b { content: [ x ] ( y ) }\n"),
        css_case('ws-around-colon', ".a{min-width: 600px;color: red;margin:0 auto}\n.b{min-width : 600px;color : red}\n"),
        css_case('ws-pseudo-class-spaces', "a : hover { color : red }\nb : focus{}\n"),
        css_case('ws-attribute-operators', "a[href ~= \"x\"]{color:red}\nb[data-x |= y]{color:blue}\nc[href ^= z]{color:green}\nd[href $= w]{color:teal}\ne[href *= v]{color:gray}\nf[href = u]{color:silver}\n"),
        css_case('ws-semicolon-before-brace', ".a { color: red ; }\n.b { ; }\n.c { color: blue;\n}\n"),
        css_case('ws-trailing-semicolon', ".a { color: red; ; }\n.b { color: blue;; }\n"),
        css_case('ws-selector-leading', "   .a   >   .b   +   .c   ~   .d   ,   .e   \n  {  \n  color   :   red   ;  \n  }  \n"),
        css_case('ws-calc', ".a { width: calc( 100% - 10px ); padding: calc(1rem + 2em); margin: calc(10px) calc(20px); }\n.b { width: calc(100% / 3); aspect-ratio: 16 / 9; grid-column: 1 / -1; }\n"),

        // numbers, units and colours
        css_case('number-leading-zero', ".a { margin: 0.5em 0.25rem -0.5px 0px 0; opacity: 0.6; transition: all 0.30s ease-in-out; }\n"),
        css_case('number-plus-and-zeros', ".a { margin: -0.5px; top: +0.5px; width: 00.5px; height: 0.0px; flex: 1 1 0.000; opacity: 0.50; z-index: 0; }\n"),
        css_case('number-after-bracket', ".a { color: rgba(0.5,0.5,0.5,1); }\n.b { background: hsla(0.5, 0.5, 0.5, 0.5); }\n"),
        css_case('zero-units', ".a { margin: 0em; top: 0vh; width: 10px; height: 0%; background-position: 0; transform: translate(0px, 0); }\n.b { padding: 0px 0em 0% 0pt 0rem 0vh 0vw 0cm 0mm 0in 0pc 0ex 0ch 0vmin 0vmax 0; }\n.c { margin:0px; top:0PX; left: 0ex; }\n.d { width: 10px0px; }\n"),
        css_case('zero-shorthand', ".a { margin: 0 0 0 0; padding: 0 0 0 0; }\n.b { margin: 0 0; }\n.c { margin: 0 0 0 0 0; }\n.d { margin: 0 0 !important; }\n.e { margin:0 0;}\n.f { margin: 0\t0; }\n.g { margin: 0  0; }\n.h { margin: -0 0; }\n"),
        css_case('background-position-zero', ".a { background-position: 0; }\n.b { background-position:0}\n.c { BACKGROUND-POSITION: 0; }\n.d { background-position: 0 0; }\n.e { background-position: 0 center; }\n"),
        css_case('hex-colours', ".a { color: #aabbcc; }\n.b { color: #AABBCC; }\n.c { color: #123456; }\n.d { color: #abcd; }\n.e { color: #abcdef; }\n.f { color: #ABCDEF; }\n.g { color:#aabbcc}\n.h { color: #aaa; }\n.i { color: #aaaaaa; }\n.j { color: #aAbBcC; }\n.k { color: #aabbccdd; }\n.l { color: #aabbccddeeff; }\n.m { background: #aabbcc, #112233; }\n.n { border-color: -#aabbcc; }\n.o { color: x#aabbcc; }\n",
            guard('D10', ".a{color:#abc}.b{color:#ABC}.c{color:#123456}.d{color:#abcd}.e{color:#abcdef}.f{color:#ABCDEF}.g{color:#abc}.h{color:#aaa}.i{color:#aaa}.j{color:#abc}.k{color:#aabbccdd}.l{color:#aabbccddeeff}.m{background:#abc,#123}.n{border-color:-#abc}.o{color:x#aabbcc}")),
        css_case('border-none', ".a { border: none; }\n.b { outline: none; }\n.c { border: none !important; }\n.d { border:none}\n.e { BORDER: none; }\n.f { border: none; outline: none; }\n.g { border-top: none; }\n.h { background: none; }\n.i { border : none; }\n.j { border: nonex; }\n"),

        // !important
        css_case('important', ".a { color: red !important; }\n.b { color: red ! important; }\n.c { color: red !IMPORTANT; }\n.d { color: red !importantx; }\n.e { color: red  !  important ; }\n"),

        // empty rules
        css_case('empty-rules', ".a {}\n.b { }\n.c\n{\n}\n@media print {\n  .d {\n  }\n}\n.e { color: red; }\n/* comment */\n.f { }\n.g{},.h{}\n.i { } .j { }\n"),
        css_case('empty-nested', "@media print { .a { } }\n@supports (display: grid) {}\n.k{}\n"),

        // selectors
        css_case('selectors', "a[href^=\"http\"]:hover::after { content: \"\"; }\ninput[type=\"checkbox\" i] { accent-color: red; }\n[title~=\"hello world\"] { color: red; }\n[data-x=\"a b\"] { color: blue; }\na[href^=\"https://\"] { color: navy; }\na[href^=http] { color: maroon; }\n[type=text] { color: teal; }\ninput[type = \"text\"] { color: red; }\n"),
        css_case('selector-attribute-unquoted', "a[href^=http]{color:red}\n.b[data-x=a]{color:blue}\n.c[lang=en]{color:green}\n.d[data-x=\"123\"]{color:gray}\n.e[data-x=\"a-b_c\"]{color:silver}\n"),

        // at-rules
        css_case('at-media', "@media screen and (min-width: 600px) and (max-width: 900px) { .a { color: red } }\n@media only screen and (orientation: landscape)\n{\n  .b { color: blue }\n}\n@media screen\nand (max-width: 600px)\n{\n  .c { color: green }\n}\n@media print, screen { .d { color: red } }\n"),
        css_case('at-supports', "@supports (display: grid) and (not (display: inline-grid)) { .a { display: grid } }\n@supports not (display: grid) { .a { float: left } }\n"),
        css_case('at-font-face', "@font-face {\n  font-family: 'Inter';\n  src: url('/fonts/inter.woff2') format('woff2'),\n       url(\"/fonts/inter.woff\") format(\"woff\");\n  unicode-range: U+0025-00FF, U+0131, U+0152-0153;\n  font-display: swap;\n}\n"),
        css_case('at-keyframes', "@keyframes spin {\n  from { transform: rotate(0deg); }\n  to { transform: rotate(360deg); }\n}\n@media (prefers-reduced-motion: reduce) {\n  * { animation: none !important; }\n}\n"),
        css_case('at-import-namespace', "@import url(\"a.css\") screen and (min-width: 600px);\n@import 'b.css';\n@namespace svg url(http://www.w3.org/2000/svg);\n"),
        css_case('at-nested', "@media screen {\n  @supports (display: grid) {\n    .a { color: red; }\n  }\n}\n@layer base {\n  .b { color: blue; }\n}\n@container (width > 400px) {\n  .c { color: green; }\n}\n"),
        css_case('at-charset-single-quotes', "@charset 'utf-8';\n.a{color:red}\n",
            guard('D10', "@charset 'utf-8';.a{color:red}")),
        css_case('at-page', "@page :first { margin: 1in; }\n@page { size: A4; }\n"),

        // url()
        css_case('url-quoted', ".a { background: url( \"data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg'/>\" ) no-repeat; }\n.b { background: url('a b.png'); }\n.c { background: url(\"x.png\"); }\n.d { background: URL(\"y.png\"); }\n"),
        css_case('url-unquoted', ".a { background: url( a.png ) no-repeat; }\n.b { background: url(http://x/y.png); }\n.c { background:url(//x/y.png)}\n.d { background: url(  a.png  ); }\n"),
        css_case('url-data-base64', ".a { background: url(data:image/png;base64,iVBORw0KGgoAAAANSUhEUg==) no-repeat; }\n.b { background: url(\"data:image/png;base64,iVBORw0KGgo=\") }\n"),
        css_case('url-data-svg', ".a { background-image: url(\"data:image/svg+xml;charset=utf-8,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 10 10'%3E%3Cpath d='M0 0'/%3E%3C/svg%3E\"); }\n"),
        css_case('url-paren', ".a { background: url(\"x(y).png\") }\n.b { background: url('a(b).png'); }\n.c { background: url(\"x y.png\"); }\n.d { background: url(\"x\\\"y.png\"); }\n",
            guard('D10', ".a{background:url(\"x(y).png\")}.b{background:url('a(b).png')}.c{background:url(\"x y.png\")}.d{background:url(\"x\\\"y.png\")}")),

        // custom properties and modern values
        css_case('custom-properties', ":root {\n  --gap: 4px;\n  --main-color: #ff0000;\n  --font: 'Figtree', sans-serif;\n}\n.a { gap: var(--gap,  10px); color: var(--main-color); font-family: var(--font); }\n",
            guard('D10', ":root{--gap:4px;--main-color:#ff0000;--font:'Figtree',sans-serif}.a{gap:var(--gap,10px);color:var(--main-color);font-family:var(--font)}")),
        css_case('modern-values', ".g { display: grid; grid-template-columns: repeat(auto-fit, minmax(100px, 1fr)); gap: 1rem 2rem; }\n.a { color: rgb(0 0 0 / 50%); background: rgb(255, 255, 255, 0.5); }\n.b { font: 12px/1.5 \"Helvetica Neue\", Arial, sans-serif; }\n.c { transition: margin-right 2s ease-in-out, padding-left .3s; transform: translate(0px, 0px) rotate(0deg); }\n.d { grid-template-areas: \"header header\" \"main side\"; }\n.e { box-shadow: 0 0 0 0 rgba(0,0,0,.5); }\n"),
        css_case('ie-hacks', ".a { *color: red; _width: 1px; }\n.b { color: blue !ie; }\n"),

        // the semicolon inserter
        css_case('semicolon-basic', ".a {\n  color: red\n}\n@media (min-width: 600px)\n{\n  .b { color: red }\n}\n@media print\n{\n  .c { display: none }\n}\n", $semi(true)),
        css_case('semicolon-trailing-comment', ".a {\n  color: red; /* primary */\n  margin: 0;\n}\n", $semi(true)),
        css_case('semicolon-missing-between', ".a {\n  color: red\n  background: brown\n}\n", $semi(true)),
        css_case('semicolon-selector-list-pseudo', ".btn:hover,\n.btn:focus {\n  color: red;\n}\na:hover,\na:focus {\n  color: red;\n}\n", $semi(true)),
        css_case('semicolon-comment-continuation', "/*\n  color: red\n*/\n.a {\n  color: red;\n}\n", $semi(true)),
        css_case('semicolon-crlf', ".a {\r\n  color: red\r\n}\r\n", $semi(true)),
        css_case('semicolon-media-prelude', "@media (min-width: 600px)\n{\n  .b { color: red }\n}\n@media screen and (min-width: 600px) and (max-width: 900px)\n{\n  .b { color: red }\n}\n", $semi(true)),
        css_case('semicolon-same-line-brace', ".a { color: red }\n.b { color: red; }\n.c {\n  color: red }\n", $semi(true)),

        // guards (design/PLAN.md D10): the port's output is given; PHP's is the evidence.
        css_case('escaped-quote', ".y { content: 'a\\'b'; }\n.z { content: \"a\\\"b\"; }\n.w { font-family: 'It\\'s'; }\n",
            guard('D10', ".y{content:'a\\'b'}.z{content:\"a\\\"b\"}.w{font-family:'It\\'s'}")),
        css_case('charset', "@charset \"UTF-8\";\n.a{color:red}\n",
            guard('D10', "@charset \"UTF-8\";.a{color:red}")),
        css_case('charset-single', "@charset 'utf-8';\n.a{color:red}\n",
            guard('D10', "@charset 'utf-8';.a{color:red}")),
        css_case('grid-template-areas-single-word', ".g { grid-template-areas: \"a\" \"b\"; }\n",
            guard('D10', ".g{grid-template-areas:\"a\" \"b\"}")),
        css_case('url-paren-guard', ".a { background: url(\"x(y).png\") }\n.b { background: url('a b.png'); }\n",
            guard('D10', ".a{background:url(\"x(y).png\")}.b{background:url('a b.png')}")),
        css_case('string-numeric', ".a::before { content: \" 0.5 0px #aabbcc\"; }\n.b::before { content: \"0.5 0px\"; }\n.c { content: \"x 0.5\"; }\n.d { background: url(\"a 0px b\") }\n",
            guard('D10', ".a::before{content:\" 0.5 0px #aabbcc\"}.b::before{content:\"0.5 0px\"}.c{content:\"x 0.5\"}.d{background:url(\"a 0px b\")}")),
        css_case('comment-bang-numeric', "/*! keep 0.5 0px #aabbcc */ .a{color:red}\n",
            guard('D10', "/*! keep 0.5 0px #aabbcc */ .a{color:red}")),
        css_case('custom-property-values', ":root {\n  --origin: 0 0;\n  --pos: background-position:0;\n  --c: #aabbcc;\n  --b: border:none;\n}\n.a { margin: 0 0; background-position: 0; border: none; color: #aabbcc; }\n",
            guard('D10', ":root{--origin:0 0;--pos:background-position:0;--c:#aabbcc;--b:border:none}.a{margin:0;background-position:0 0;border:0;color:#abc}")),
        css_case('hex-eight-digits', ".a { color: #ffeeddcc; }\n.b { color: #aabbcc; }\n",
            guard('D10', ".a{color:#ffeeddcc}.b{color:#abc}")),
        css_case('hex-long-run', ".a { color: #aaaaaaaaaaaaaaaaaaaa; }\n",
            guard('D10', ".a{color:#aaaaaaaaaaaaaaaaaaaa}")),
    ],
];
