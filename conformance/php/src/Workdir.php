<?php

declare(strict_types=1);

namespace OxbladeMinifyConformance;

/** The throwaway application directories of the HTTP, asset and helper cases. */
final class Workdir
{
    public const VIEW = '{!! $html !!}';

    private static string $root;

    /** Creates conformance/php/.work and returns it; removed by cleanup(). */
    public static function root(): string
    {
        if (! isset(self::$root)) {
            self::$root = dirname(__DIR__) . '/.work';
            self::remove(self::$root);
            mkdir(self::$root, 0700, true);
        }

        return self::$root;
    }

    /**
     * A fresh application directory for a case: the view, the compiled-view and storage directories,
     * and the files and symlinks of its tree.
     */
    public static function application(array $case, ?array $tree = null): string
    {
        $base = self::root() . '/' . preg_replace('/[^A-Za-z0-9._-]/', '_', (string) $case['id']);
        self::remove($base);
        foreach (['resources/views', 'storage/framework/views', 'storage/framework/cache', 'bootstrap/cache',
            'resources/css', 'resources/js'] as $dir) {
            self::directory($base . '/' . $dir);
        }
        file_put_contents($base . '/resources/views/page.blade.php', self::VIEW);

        foreach ((array) ($tree['files'] ?? []) as $path => $content) {
            self::write($base, $path, Json::bytes($content));
        }

        foreach ((array) ($tree['symlinks'] ?? []) as $link => $target) {
            $path = $base . '/' . $link;
            @unlink($path);
            symlink($target, $path);
        }

        foreach ((array) ($tree['directories'] ?? []) as $dir) {
            self::directory($base . '/' . $dir);
        }

        return $base;
    }

    public static function write(string $base, string $path, string $content): void
    {
        $full = $base . '/' . $path;
        is_dir(dirname($full)) || mkdir(dirname($full), 0700, true);
        file_put_contents($full, $content);
    }

    private static function directory(string $path): void
    {
        is_dir($path) || mkdir($path, 0700, true);
    }

    public static function cleanup(): void
    {
        if (isset(self::$root)) {
            self::remove(self::$root);
        }
    }

    private static function remove(string $path): void
    {
        if (is_link($path) || is_file($path)) {
            unlink($path);

            return;
        }

        if (! is_dir($path)) {
            return;
        }

        foreach (scandir($path) ?: [] as $entry) {
            if ($entry !== '.' && $entry !== '..') {
                self::remove($path . '/' . $entry);
            }
        }
        rmdir($path);
    }
}
