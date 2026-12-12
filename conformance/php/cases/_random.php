<?php

declare(strict_types=1);

// A deterministic random sequence for the random corpora: a 31-bit linear congruential generator over
// PHP integers, so every PHP version gives the same inputs.

require_once __DIR__ . '/_helpers.php';

final class RandomSequence
{
    private int $state;

    public function __construct(int $seed)
    {
        $this->state = $seed & 0x7FFFFFFF;
    }

    /** An integer from `$min` to `$max`. */
    public function int(int $min, int $max): int
    {
        $this->state = ($this->state * 1103515245 + 12345) & 0x7FFFFFFF;

        return $min + ($this->state % ($max - $min + 1));
    }

    /** Whether a chance of one in `$n` comes off. */
    public function one_in(int $n): bool
    {
        return $this->int(1, $n) === 1;
    }

    public function pick(array $items): mixed
    {
        return $items[$this->int(0, count($items) - 1)];
    }

    /** A whitespace run: the ones minifiers meet, including none. */
    public function ws(): string
    {
        return $this->pick([' ', ' ', "\n", "\n  ", "\n    ", "\t", "\r\n", '  ', " \n ", '', '']);
    }
}

// Fixed shapes from the release audit, alongside the seeded corpus.
const AUDITED_HTML = ['<p a=>x</p>', '<!-- a --!> kept <!-- b -->', '<!-->a<!----->b'];
