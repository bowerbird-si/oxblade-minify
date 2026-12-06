<?php

declare(strict_types=1);

// A seeded corpus of stylesheets built from the pieces the PHP expressions act on: units, zeros, hex
// colours, strings, comments, urls, at-rules and whitespace of every kind.

require_once __DIR__ . '/_random.php';

$random = new RandomSequence(20261206);

$selectors = ['.a', '.b-c', '#id', 'div > p', 'a:hover', 'a:hover,', 'input[type="text"]', '[data-x^=y]', '*',
    '.a, .b', '.x::before', '.y::after', 'a[href^="http"]', 'p + span ~ a , b', '.B', '_x', '-y-'];
$declarations = ['color: #aabbcc', 'color: #ABCDEF', 'color: #123456', 'color: #aabbccdd', 'margin: 0 0 0 0',
    'margin: 0px', 'margin: 0 0 0 0 0', 'background-position: 0', 'background-position: 0 0',
    'font-family: \'Figtree\', sans-serif', 'font-family: "Open Sans"', "font-family: 'Lato'",
    'content: "x y"', "content: ''", 'content: ""', 'content: "0.5 0px #aabbcc"', 'border: none', 'outline: none',
    'border-top: none', 'width: calc(100% - 10px)', 'opacity: 0.50', 'padding: .5em 00.5px', 'top: +0.5px',
    'background: url("a.png")', 'background: url( a.png )', 'background: url("x(y).png")', 'background: url(//x/y.png)',
    'transform: translate(0px, 0)', '--custom: 0 0', '--pos: background-position:0', 'grid-template-areas: "a" "b"',
    'color: red !important', 'color: red !IMPORTANT', 'transition: margin-right 2s ease-in-out', 'z-index: 0',
    'width: 0em', 'height: 0%', 'flex: 1 1 0.000', 'width: 10px', 'color: rgb(0 0 0 / 50%)', 'gap: 1rem  2rem',
    'aspect-ratio: 16 / 9', 'display: grid', 'padding: 0px 0em 0% 0rem 0ch', 'filter: progid:X.gradient(startColorstr=\'#80000000\')'];
$comments = ['/* c */', '/*! keep */', "/* a\nb */", '/* "str" */', "/* it's */", '/*/*/', '/*/ */'];
$statements = ['@charset "UTF-8";', "@charset 'utf-8';", '@import url("x.css");', "@import 'y.css';",
    '@namespace svg url(http://www.w3.org/2000/svg);'];
$blocks = ['@media (min-width: 600px)', '@supports (display: grid)', '@media print', '@media screen and (max-width: 900px)',
    '@font-face', '@keyframes x', '@layer base'];

/** A rule: a selector, or an at-rule with rules in it. */
$rule = function (int $depth) use ($random, $selectors, $declarations, $comments, $blocks, &$rule): string {
    if ($depth < 2 && $random->one_in(4)) {
        $inner = '';

        for ($n = $random->int(0, 2); $n > 0; $n--) {
            $inner .= $rule($depth + 1) . $random->ws();
        }

        return $random->pick($blocks) . $random->ws() . '{' . $random->ws() . $inner . $random->ws() . '}';
    }

    $css = $random->pick($selectors) . $random->ws() . '{' . $random->ws();

    for ($n = $random->int(0, 4); $n > 0; $n--) {
        $css .= ($random->one_in(6) ? $random->pick($comments) . $random->ws() : '')
            . $random->pick($declarations) . ($random->one_in(8) ? '' : ';') . $random->ws();
    }

    return $css . ($random->one_in(8) ? $random->pick($comments) : '') . $random->ws() . '}';
};

$cases = [];

for ($index = 0; $index < 150; $index++) {
    $css = $random->one_in(5) ? '' : $random->pick($statements) . $random->ws();

    for ($n = $random->int(1, 5); $n > 0; $n--) {
        $css .= ($random->one_in(7) ? $random->pick($comments) . $random->ws() : '') . $rule(0) . $random->ws();
    }

    $cases[] = css_case(sprintf('random-css-%03d', $index), $css, ['insert_semicolon' => $random->one_in(4)]);
}

return [
    'description' => 'A seeded corpus of stylesheets, for the differential test of the CSS minifier.',
    'cases' => $cases,
];
