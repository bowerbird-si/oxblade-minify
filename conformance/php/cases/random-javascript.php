<?php

declare(strict_types=1);

// A seeded corpus of scripts built from the statements, literals, comments and whitespace the PHP
// expressions act on.

require_once __DIR__ . '/_random.php';

$random = new RandomSequence(20261207);

$statements = [
    'var a = 1;', 'let b = 2', 'const c = "s";', "const d = 't'", 'var e = 0.5 + 1e3;', 'var f = 1 .toString();',
    "function f(x) {\n  return x + 1;\n}", "function g(a,\nb) {\n  return a - -b\n}", "if (a) {\n  b();\n} else {\n  c();\n}",
    'for (var i = 0; i < 3; i++) {}', 'arr.map(function (x) { return x * 2; })', 'obj[\'key\']', 'obj["k2"]', "n[0]['x']",
    "var o = {'a': 1, 'b': 2};", "var p = {'if': 1, '2': 2, 'a-b': 3};", 'const q = `tpl ${x} end`;', "const r = `a\n  b`;",
    'const s = `x ${ y + z } w`;', '/re[a-z]+/g.test(s)', 'var t = a / b / c;', 'var u = a - -1;', 'var v = b + +c;',
    'var w = x++ + y;', '/* block */', "/* a\nb */", '/*! keep */', '/*@cc_on x @*/', '// line', '// line https://x.y/z',
    'var z = "not // a";', "var A = 'a/*b*/c';", 'class A { #x = 1; m() { return this.#x; } }', 'async () => { await p; }',
    'const {a, b} = o;', '[1, 2, 3].join("")', 'try { g(); } catch (e) {}', 'switch (a) { case 1: break; default: }',
    'label: for (;;) { break label; }', 'x = y ?? z;', 'a?.b?.[c]?.(d);', 'new Date().getTime();', "typeof x === 'string'",
    'var B = /a\\/b/;', 'var C = /[/]/;', 'var D = "a;}b";', "var E = '</script>';", 'var F = {a:1};',
    'do { x++; } while (x < 3)', "a\n!b", "b\n\"c\"", "c\n`d`", "d\n++e", "function h() {\n  return\n  {a: 1}\n}",
    "if (a) {}\n(function () {})();", "x++\n(y);", "const G = 1\n.toString();", "var H = a\n=> a;", 'export const I = 2;',
    'var J = `x${y}`;', 'var K = "it\'s";', "var L = 'a\\\\b';", "x = y\n  .z()\n  .w();", 'return;', 'let M = - -1;',
];
$joins = ["\n", "\n", "\n\n", "\n  ", " ", ";\n", ";\n\n", "\r\n", ";\r\n", "\n// between\n"];

$cases = [];

for ($index = 0; $index < 150; $index++) {
    $js = $random->one_in(6) ? $random->pick(["/* head */\n", "#!/usr/bin/env node\n", "  \n", "\n"]) : '';

    for ($n = $random->int(1, 6); $n > 0; $n--) {
        $js .= ($random->one_in(8) ? $random->pick(['/* c */', '// c' . "\n", ' ']) : '')
            . $random->pick($statements) . $random->pick($joins);
    }

    $semicolon = $random->one_in(4);

    if ($semicolon) {
        // the inserter is for code without its semicolons
        $js = str_replace(';', '', $js);
    }

    $cases[] = js_case(sprintf('random-javascript-%03d', $index), $js, ['insert_semicolon' => $semicolon]);
}

return [
    'description' => 'A seeded corpus of scripts, for the differential test of the JavaScript minifier.',
    'cases' => $cases,
];
