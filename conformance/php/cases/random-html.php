<?php

declare(strict_types=1);

// A seeded corpus of markup built from the tags, text, comments and whitespace PHP's ten expressions
// act on. It has none of what the port protects: no `pre`, no whitespace in an attribute value, no
// removable comment between inline parts. So the port's PHP policy must give PHP's bytes for every
// case of it.

require_once __DIR__ . '/_random.php';

$random = new RandomSequence(20261209);

$tags = [
    '<div>', '</div>', '<p>', '</p>', '<span>', '</span>', '<b>', '</b>', '<i>', '</i>', '<em class="x">', '</em>',
    '<strong>', '</strong>', '<a href="/foo">', '</a>', '<a href="foo">', '<ul>', '<li>', '</li>', '<button>', '</button>',
    '<img src="x.png">', '<input type="text">', '<img>', '<input>', '<img alt="a">', '<input value="y" />',
    '<br>', '<br/>', '<hr />', '<!DOCTYPE html>', '<![if !IE]>', '<![endif]>',
];
$text = [
    'Hello', 'world', 'a', 'b', 'Word1', 'word2.', 'text', 'End', '5', '&amp;', '&nbsp;',
    'x&nbsp;&nbsp;y', 'x&nbsp;&nbsp;y&nbsp;&nbsp;z', 'a&nbsp;&nbsp;&nbsp;b', '&nbsp;&nbsp;x',
];
$tricky = [
    'a < b', 'x > y', '5 > 3', '<>', '</>', '<!x>', '<?pi?>', '<!-- unclosed', '-->',
    '<IMG SRC="x">', '<INPUT>', '&nbsp;&nbsp; <p>', '<![CDATA[ x > y ]]>', '<A HREF="/x">', '</div >',
    '<p  class="a"  >', '<span/>', '<a href=foo>', "<a href='x'>", '<IMG src=x >y</img>',
];
$conditional = ['<!--[if IE]>', '<!--[if lt IE 9]><![endif]-->', '<!--[if !IE]><!-->', '<!--[if gte IE 9]>x<![endif]-->'];
$comments = ['<!-- c -->', "<!-- a\nb -->", '<!-- note -->'];
$whitespace = ["\n", "\n", "\n\n", "\n  ", "\n    ", ' ', '  ', "\t", "\r\n", " \n ", ''];

$cases = [];

for ($index = 0; $index < 150; $index++) {
    // half of the corpus keeps its comments, so that the expressions run with comments in the text
    $keep = (bool) $random->int(0, 1);
    $html = $random->one_in(6) ? $random->pick(["  \n", "\n"]) : '';

    for ($n = $random->int(3, 12); $n > 0; $n--) {
        $piece = match ($random->int(0, 11)) {
            0, 1, 2, 3, 4, 5 => $random->pick($tags),
            6, 7 => $random->pick($text),
            8, 9 => $random->pick($tricky),
            default => $random->pick($conditional),
        };

        if ($keep && $random->one_in(4)) {
            $piece = $random->pick($comments);
        }

        $html .= $piece . $random->pick($whitespace);
    }

    $cases[] = html_case(sprintf('random-html-%03d', $index), $html, ['remove_comments' => !$keep]);
}

foreach (AUDITED_HTML as $index => $html) {
    $cases[] = html_case(sprintf('random-html-audit-%03d', $index), $html);
}

return [
    'description' => 'A seeded corpus of markup without anything the port protects, for the differential test of the HTML stage under PHP\'s policy.',
    'cases' => $cases,
];
