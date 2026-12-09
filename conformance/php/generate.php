<?php

declare(strict_types=1);

// Runs every case in conformance/cases through fahlisaputra/laravel-minify v1.2.5 and writes
// conformance/fixtures/<group>.json and conformance/fixtures/manifest.json. Run by conformance/generate.sh.
// A case where PHP throws ends the run with an error, unless the case expects it (the helper group).

require __DIR__ . '/vendor/autoload.php';

use OxbladeMinifyConformance\Json;
use OxbladeMinifyConformance\Run;
use OxbladeMinifyConformance\Workdir;

$root = dirname(__DIR__);
$casesDirectory = $root . '/cases';
$fixtures = $root . '/fixtures';
@mkdir($fixtures, 0700, true);

$lock = json_decode((string) file_get_contents(__DIR__ . '/composer.lock'), true, 512, JSON_THROW_ON_ERROR);
$packages = [];

foreach ([$lock['packages'], $lock['packages-dev'] ?? []] as $list) {
    foreach ($list as $package) {
        $packages[$package['name']] = $package['version'];
    }
}

ksort($packages);

$provenance = [
    'generator' => 'conformance/php/generate.php',
    'php' => PHP_VERSION,
    'packages' => $packages,
    'libxml2' => LIBXML_DOTTED_VERSION,
    'pcre2' => PCRE_VERSION,
];

$encode = static function (mixed $value) use (&$encode): mixed {
    if (is_array($value)) {
        return array_map($encode, $value);
    }

    return is_string($value) ? Json::string($value) : $value;
};

$files = [];
$count = 0;

foreach (array_merge(glob($casesDirectory . '/*.json') ?: []) as $file) {
    $group = basename($file, '.json');
    $definition = json_decode((string) file_get_contents($file), true, 512, JSON_THROW_ON_ERROR);
    $trees = $definition['trees'] ?? [];
    $out = [];

    foreach ($definition['cases'] as $case) {
        $result = match ($group) {
            'css' => Run::css($case),
            'javascript' => Run::javascript($case),
            'html' => Run::html($case),
            'document' => Run::document($case),
            'http' => Run::http($case),
            'assets' => Run::assets($case, $trees[$case['tree'] ?? 'default'] ?? []),
            'helper' => Run::helper($case, $trees[$case['tree'] ?? 'default'] ?? []),
            'random-css' => Run::css($case),
            'random-javascript' => Run::javascript($case),
            'random-html' => Run::html($case),
            default => throw new InvalidArgumentException("unknown case group {$group}"),
        };
        $out[] = ['id' => $case['id']] + array_diff_key($case, ['id' => true]) + $result;
    }

    $count += count($out);
    $files[$group . '.json'] = count($out);
    $document = ['generated_by' => $provenance, 'group' => $group] + array_diff_key($definition, ['cases' => true, 'trees' => true])
        + ['cases' => $encode($out)];
    file_put_contents("{$fixtures}/{$group}.json", Json::dump($document));
}

// a fixture file of a group that no longer exists goes; random-differences.json is hand maintained
foreach (array_diff(array_map('basename', glob($fixtures . '/*.json') ?: []), array_keys($files), ['manifest.json', 'random-differences.json']) as $stale) {
    unlink("{$fixtures}/{$stale}");
}

$manifest = [
    'generated_by' => $provenance,
    'case_count' => $count,
    'files' => $files,
];
file_put_contents("{$fixtures}/manifest.json", Json::dump($manifest));
Workdir::cleanup();

echo "{$count} cases in ", count($files), " fixture files\n";
