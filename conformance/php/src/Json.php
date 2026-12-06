<?php

declare(strict_types=1);

namespace OxbladeMinifyConformance;

/** Stable JSON for cases and fixtures: pretty, literal slashes and Unicode, sorted where PHP has no order. */
final class Json
{
    public static function dump(mixed $value): string
    {
        return json_encode($value, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE
            | JSON_INVALID_UTF8_SUBSTITUTE | JSON_THROW_ON_ERROR) . "\n";
    }

    /** A byte string for JSON: itself when it is UTF-8, otherwise base64. */
    public static function string(string $value): mixed
    {
        if (preg_match('//u', $value) === 1) {
            return $value;
        }

        return ['base64' => base64_encode($value)];
    }

    /** The inverse of string(): a byte string from a case value. */
    public static function bytes(mixed $value): string
    {
        if (is_array($value)) {
            return (string) base64_decode($value['base64'] ?? '', true);
        }

        return (string) $value;
    }

    /** @return array<string, string> */
    public static function headers(iterable $headers): array
    {
        $out = [];

        foreach ($headers as $name => $value) {
            $out[strtolower((string) $name)] = implode(', ', array_map(strval(...), (array) $value));
        }

        ksort($out);

        return $out;
    }

    /** The headers of a response that the cases compare, with sorted names. */
    public static function responseHeaders(\Symfony\Component\HttpFoundation\Response $response): array
    {
        // `last-modified` is left out: a file's modification time isn't reproducible.
        $keep = ['content-type', 'x-content-type-options', 'content-length', 'location', 'content-disposition',
            'content-range', 'etag', 'content-encoding', 'vary', 'cache-control', 'trailer'];
        $all = self::headers($response->headers->all());

        return array_intersect_key($all, array_flip($keep));
    }
}
