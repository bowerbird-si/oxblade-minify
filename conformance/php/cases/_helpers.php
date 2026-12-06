<?php

declare(strict_types=1);

// The constructors of case definitions, shared by cases/*.php.

function css_case(string $id, string $css, array $extra = []): array
{
    return ['id' => $id, 'ability' => 'css.replace', 'css' => $css] + $extra;
}

function js_case(string $id, string $js, array $extra = []): array
{
    return ['id' => $id, 'ability' => 'javascript.replace', 'js' => $js] + $extra;
}

function html_case(string $id, string $html, array $extra = []): array
{
    return ['id' => $id, 'ability' => 'middleware.html', 'html' => $html] + $extra;
}

/** A guard case: the port's output is given, PHP's is recorded next to it as evidence. */
function guard(string $difference, string $rust, array $extra = []): array
{
    return ['guard' => $difference, 'assert' => 'rust', 'rust' => $rust] + $extra;
}

/** A full document for the middleware pipeline cases. */
function page(string $head, string $body): string
{
    return "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n    <meta charset=\"utf-8\">\n    <title>Demo</title>\n"
        . $head . "</head>\n<body>\n" . $body . "</body>\n</html>\n";
}

return 1;
